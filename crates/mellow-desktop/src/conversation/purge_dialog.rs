//! "/clear" (`ClearMessagesDialog.svelte`, ADR-0068): how many of the channel's newest messages
//! go, optionally only one person's, those holding some text, with a link or a file, or sent
//! lately. While the filters hold, the instance counts what would go ("12 messages will be
//! deleted", the body's first line), asked again a moment after each change; "Delete" then purges for everyone and the
//! dialog stays busy until the instance answers. Problems with the number are said once "Delete" is
//! pressed. The rules live in client-core's `purge_form`.
//!
//! shortcut: "Sent" is a group of radio rows rather than the web's drop-down, as the poll's
//! duration; a select primitive would bring both closer to the web.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Task, WeakEntity, Window, div,
};
use gpui_component::input::{InputEvent, InputState};
use mellow_client_core::shared_logic::poll_form::character_count;
use mellow_client_core::shared_logic::purge_form::{
    PURGE_PERIODS_IN_HOURS, PurgeAuthor, PurgeDraft, purge_author_of, purge_draft_problems,
    purge_request_of,
};
use mellow_protocol::{
    MAXIMUM_PURGE_CONTAINS_LENGTH, MAXIMUM_PURGED_MESSAGES, PublicUser, PurgeMessagesRequest,
};

use crate::components::{
    ChoiceGroup, ChoiceLegend, ChoiceOption, ModalDialog, ModalDialogEvent, Switch, TextField,
    with_type,
};
use crate::i18n::strings;
use crate::session::now_unix_milliseconds;
use crate::theme::tokens::{COMPONENT_DIALOG_SECTION_GAP, SPACE_SM, TYPE_BODY};
use crate::theme::{color, length, theme};

/// Long enough to let a number or a word be typed whole before counting.
const PREVIEW_DELAY: Duration = Duration::from_millis(400);

/// The instance's answer: the count, or the sentence saying why it failed.
pub(super) type PurgeAnswer = Box<dyn FnOnce(Result<u32, String>, &mut App)>;
/// Asks the instance: a `dry_run` counts, otherwise it deletes.
pub(super) type Purger = Rc<dyn Fn(PurgeMessagesRequest, PurgeAnswer, &mut App)>;

/// What the instance said would go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Preview {
    /// The filters do not hold, or the count failed.
    Hidden,
    Counting,
    Count(u32),
}

/// The purge went through: how many messages went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Purged(pub u32);

pub(super) struct PurgeForm {
    count: Entity<InputState>,
    author: Entity<InputState>,
    contains: Entity<InputState>,
    has_link: bool,
    has_file: bool,
    period_hours: u32,
    /// The server's members and the channel's authors: who "From" can name.
    people: Vec<PublicUser>,
    has_tried_deleting: bool,
    preview: Preview,
    /// The question last counted, without its time but with its period (built at time zero, every
    /// period reads the same): a change of anything else asks nothing new.
    previewed: Option<(PurgeMessagesRequest, u32)>,
    preview_generation: u64,
    preview_task: Option<Task<()>>,
    purger: Purger,
    dialog: WeakEntity<ModalDialog>,
    subscriptions: Vec<Subscription>,
}

impl EventEmitter<Purged> for PurgeForm {}

/// Opens the dialog over the window, focus in "How many"; the form says `Purged` once done.
pub(super) fn open_purge_dialog(
    channel_name: &str,
    people: Vec<PublicUser>,
    purger: Purger,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<ModalDialog>, Entity<PurgeForm>) {
    let words = strings(cx).purge();
    let form = cx.new(|cx| PurgeForm::new(people, purger, window, cx));
    let body = form.clone().into();
    let dialog = cx.new(|cx| {
        ModalDialog::new(words.title(), strings(cx).common().cancel(), window, cx)
            .subtitle(words.subtitle(channel_name))
            .submit(words.submit(), words.deleting(), true)
            .body(body)
    });
    form.update(cx, |form, cx| {
        let submitted = cx.subscribe_in(
            &dialog,
            window,
            |form: &mut PurgeForm, _, event: &ModalDialogEvent, window, cx| {
                if *event == ModalDialogEvent::Submitted {
                    form.delete(window, cx);
                }
            },
        );
        form.subscriptions.push(submitted);
        form.dialog = dialog.downgrade();
        form.count.update(cx, |count, cx| count.focus(window, cx));
        form.refresh_preview(cx);
    });
    (dialog, form)
}

/// Asks once the form's update ends: an answer that comes at once (a test's, a closed session's)
/// must not update the form while it is still being updated.
fn ask(purger: Purger, request: PurgeMessagesRequest, answer: PurgeAnswer, cx: &mut App) {
    cx.defer(move |cx| purger(request, answer, cx));
}

impl PurgeForm {
    fn new(
        people: Vec<PublicUser>,
        purger: Purger,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let words = strings(cx).purge();
        let draft = PurgeDraft::default();
        let count = cx.new(|cx| InputState::new(window, cx).default_value(draft.count));
        let author =
            cx.new(|cx| InputState::new(window, cx).placeholder(words.author_placeholder()));
        let contains =
            cx.new(|cx| InputState::new(window, cx).placeholder(words.contains_placeholder()));
        let subscriptions = [&count, &author, &contains]
            .into_iter()
            .map(|field| {
                cx.subscribe_in(
                    field,
                    window,
                    |form: &mut Self, _, event: &InputEvent, _, cx| match event {
                        InputEvent::PressEnter { .. } => {
                            if let Some(dialog) = form.dialog.upgrade() {
                                dialog.update(cx, ModalDialog::submit_now);
                            }
                        }
                        InputEvent::Change => {
                            form.refresh_preview(cx);
                            cx.notify();
                        }
                        _ => {}
                    },
                )
            })
            .collect();
        Self {
            count,
            author,
            contains,
            has_link: draft.has_link,
            has_file: draft.has_file,
            period_hours: draft.period_hours,
            people,
            has_tried_deleting: false,
            preview: Preview::Hidden,
            previewed: None,
            preview_generation: 0,
            preview_task: None,
            purger,
            dialog: WeakEntity::new_invalid(),
            subscriptions,
        }
    }

    fn draft(&self, cx: &App) -> PurgeDraft {
        let text = |input: &Entity<InputState>| input.read(cx).value().to_string();
        PurgeDraft {
            count: text(&self.count),
            author: text(&self.author),
            contains: text(&self.contains),
            has_link: self.has_link,
            has_file: self.has_file,
            period_hours: self.period_hours,
        }
    }

    fn author_of(&self, draft: &PurgeDraft) -> PurgeAuthor {
        purge_author_of(&draft.author, &self.people)
    }

    #[cfg(test)]
    pub(super) fn preview(&self) -> Preview {
        self.preview
    }

    /// Counts again, a moment after the last change, when the question changed.
    fn refresh_preview(&mut self, cx: &mut Context<Self>) {
        let draft = self.draft(cx);
        let author = self.author_of(&draft);
        let question =
            purge_request_of(&draft, author, 0, true).map(|request| (request, draft.period_hours));
        if question == self.previewed && self.preview_task.is_some() {
            return;
        }
        self.previewed.clone_from(&question);
        self.preview_generation += 1;
        let generation = self.preview_generation;
        if question.is_none() {
            self.preview = Preview::Hidden;
            self.preview_task = None;
            return;
        }
        self.preview = Preview::Counting;
        self.preview_task = Some(cx.spawn(async move |form, cx| {
            cx.background_executor().timer(PREVIEW_DELAY).await;
            let _ = form.update(cx, |form, cx| {
                // The period counts back from now, so the time is read when the question goes.
                let draft = form.draft(cx);
                let author = form.author_of(&draft);
                let Some(request) = purge_request_of(&draft, author, now_unix_milliseconds(), true)
                else {
                    return;
                };
                let answered = cx.entity().downgrade();
                let answer: PurgeAnswer = Box::new(move |answer, cx| {
                    let _ = answered.update(cx, |form, cx| {
                        if form.preview_generation == generation {
                            // A failed count says nothing: "Delete" still says why if it fails.
                            form.preview = answer.map_or(Preview::Hidden, Preview::Count);
                            cx.notify();
                        }
                    });
                });
                ask(form.purger.clone(), request, answer, cx);
            });
        }));
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.draft(cx);
        let author = self.author_of(&draft);
        let problems = purge_draft_problems(&draft, author);
        let Some(request) = purge_request_of(&draft, author, now_unix_milliseconds(), false) else {
            self.has_tried_deleting = true;
            let first_with_problem = if problems.is_count_invalid {
                &self.count
            } else if problems.is_author_unknown {
                &self.author
            } else {
                &self.contains
            };
            first_with_problem.update(cx, |field, cx| field.focus(window, cx));
            cx.notify();
            return;
        };
        let Some(dialog) = self.dialog.upgrade() else {
            return;
        };
        dialog.update(cx, |dialog, cx| {
            dialog.set_busy(true, cx);
            dialog.set_error(None, cx);
        });
        let form = cx.entity().downgrade();
        let answer: PurgeAnswer = Box::new(move |answer, cx| {
            dialog.update(cx, |dialog, cx| dialog.set_busy(false, cx));
            match answer {
                Ok(count) => {
                    let _ = form.update(cx, |_, cx| cx.emit(Purged(count)));
                }
                Err(sentence) => {
                    dialog.update(cx, |dialog, cx| dialog.set_error(Some(sentence.into()), cx));
                }
            }
        });
        ask(self.purger.clone(), request, answer, cx);
    }

    fn render_switches(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let words = strings(cx).purge();
        let link_entity = cx.entity();
        let file_entity = cx.entity();
        div()
            .flex()
            .flex_col()
            .gap(length(SPACE_SM))
            .child(
                Switch::new("purge-dialog-links", self.has_link, words.with_links())
                    .without_divider()
                    .on_change(move |is_on, _, cx| {
                        link_entity.update(cx, |form, cx| {
                            form.has_link = is_on;
                            form.refresh_preview(cx);
                            cx.notify();
                        });
                    }),
            )
            .child(
                Switch::new("purge-dialog-files", self.has_file, words.with_files())
                    .without_divider()
                    .on_change(move |is_on, _, cx| {
                        file_entity.update(cx, |form, cx| {
                            form.has_file = is_on;
                            form.refresh_preview(cx);
                            cx.notify();
                        });
                    }),
            )
    }

    fn render_period(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let words = strings(cx).purge();
        let entity = cx.entity();
        let options = PURGE_PERIODS_IN_HOURS
            .iter()
            .map(|hours| ChoiceOption::new(words.period_option(i64::from(*hours))))
            .collect();
        let checked = PURGE_PERIODS_IN_HOURS
            .iter()
            .position(|hours| *hours == self.period_hours)
            .unwrap_or(0);
        ChoiceGroup::new("purge-dialog-period", words.period(), options, checked)
            .legend(ChoiceLegend::Field)
            .on_select(move |index, _, cx| {
                entity.update(cx, |form, cx| {
                    if let Some(hours) = PURGE_PERIODS_IN_HOURS.get(index) {
                        form.period_hours = *hours;
                    }
                    form.refresh_preview(cx);
                    cx.notify();
                });
            })
    }
}

impl Render for PurgeForm {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let words = catalogue.purge();
        let draft = self.draft(cx);
        let problems = purge_draft_problems(&draft, self.author_of(&draft));
        let maximum = i64::from(MAXIMUM_PURGED_MESSAGES);
        let count = TextField::new("purge-dialog-count", words.count(), &self.count)
            .helper(words.count_hint(maximum));
        let count = if problems.is_count_invalid && self.has_tried_deleting {
            count.error(words.whole_number_up_to(maximum))
        } else {
            count
        };
        let author = TextField::new("purge-dialog-author", words.author(), &self.author);
        let author = if problems.is_author_unknown {
            author.error(words.author_unknown(draft.author.trim()))
        } else {
            author
        };
        let contains = TextField::new("purge-dialog-contains", words.contains(), &self.contains);
        let contains = if character_count(&draft.contains) > MAXIMUM_PURGE_CONTAINS_LENGTH {
            contains.error(
                catalogue
                    .polls()
                    .text_too_long(i64::try_from(MAXIMUM_PURGE_CONTAINS_LENGTH).unwrap_or(0)),
            )
        } else {
            contains
        };
        let preview = match self.preview {
            Preview::Hidden => None,
            Preview::Counting => Some(words.counting().to_owned()),
            Preview::Count(count) => Some(words.preview(i64::from(count))),
        };
        // First, where it stays in view however the body scrolls; its line stays while empty, so
        // the fields do not move as the count comes and goes.
        let preview = with_type(div(), TYPE_BODY)
            .min_h(length(TYPE_BODY.font_size * TYPE_BODY.line_height))
            .text_color(color(tokens.color_text_heading))
            .children(preview);
        div()
            .flex()
            .flex_col()
            .gap(length(COMPONENT_DIALOG_SECTION_GAP))
            .child(preview)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(length(SPACE_SM))
                    .child(div().flex_1().min_w_0().child(count))
                    .child(div().flex_1().min_w_0().child(author)),
            )
            .child(contains)
            .child(self.render_period(cx))
            .child(self.render_switches(cx))
    }
}

impl std::fmt::Debug for PurgeForm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PurgeForm")
            .field("preview", &self.preview)
            .finish_non_exhaustive()
    }
}

impl super::ConversationView {
    /// The composer's "/clear", in the dialog slot the confirmations use; the result is said above
    /// the composer, as a forward's.
    pub(super) fn open_clear_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.open_conversation.as_ref() else {
            return;
        };
        let (channel_id, guild_id) = (open.channel_id, open.guild_id);
        let state = self.session.read(cx).state();
        let Some(channel_name) = state
            .guild_channel(channel_id)
            .map(|channel| channel.name.clone())
        else {
            return;
        };
        // The members, and the channel's authors who may have left.
        let people: Vec<PublicUser> = guild_id
            .map(|guild_id| state.members(guild_id))
            .unwrap_or_default()
            .iter()
            .map(|member| member.user.clone())
            .chain(
                state
                    .messages(channel_id)
                    .iter()
                    .map(|message| message.author.clone()),
            )
            .collect();
        let session = self.session.downgrade();
        let purger: Purger = Rc::new(move |request, answer, cx| {
            let Some(session) = session.upgrade() else {
                return;
            };
            let summary = strings(cx).purge().failed();
            session.update(cx, |session, cx| {
                session.send_settings_request(
                    "purge messages",
                    move |rest| async move { rest.purge_messages(channel_id, &request).await },
                    cx,
                    move |result, cx| {
                        let pending = crate::strings_pending_i18n::strings(cx);
                        answer(
                            result.map(|result| result.count).map_err(|error| {
                                crate::sign_in_form::describe_error(&error, summary, pending)
                            }),
                            cx,
                        );
                    },
                );
            });
        });
        let (dialog, form) = open_purge_dialog(&channel_name, people, purger, window, cx);
        let on_purged = cx.subscribe_in(
            &form,
            window,
            |view, _, Purged(count): &Purged, window, cx| {
                let sentence = strings(cx).purge().done(i64::from(*count));
                view.notice = Some(sentence.clone().into());
                view.announcement = sentence.into();
                view.confirmation = None;
                view.focus_composer(window, cx);
                cx.notify();
            },
        );
        let closed = cx.subscribe(&dialog, |view, _, event: &ModalDialogEvent, cx| {
            if *event == ModalDialogEvent::Closed {
                view.confirmation = None;
                cx.notify();
            }
        });
        self.confirmation = Some((dialog, Subscription::join(on_purged, closed)));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui::{TestAppContext, VisualTestContext};
    use mellow_protocol::Snowflake;

    use super::super::tests::open_general;
    use super::*;

    const SPAMMER: u64 = 77;

    fn spammer() -> PublicUser {
        PublicUser {
            id: Snowflake::from_raw(SPAMMER),
            username: "spammer".into(),
            display_name: "Spam Bot".into(),
            avatar: None,
            banner: None,
        }
    }

    /// Past the preview's wait, with every answer delivered.
    fn wait_for_preview(cx: &mut VisualTestContext) {
        cx.executor().advance_clock(PREVIEW_DELAY);
        cx.run_until_parked();
    }

    fn type_in(
        form: &Entity<PurgeForm>,
        field: fn(&PurgeForm) -> &Entity<InputState>,
        text: &str,
        cx: &mut VisualTestContext,
    ) {
        cx.update(|window, cx| {
            let input = field(form.read(cx)).clone();
            input.update(cx, |input, cx| input.focus(window, cx));
        });
        cx.simulate_input(text);
        cx.run_until_parked();
    }

    #[gpui::test]
    fn another_period_counts_again(cx: &mut TestAppContext) {
        let (view, _session, cx) = open_general(cx, Vec::new(), None);
        let asked: Rc<RefCell<Vec<PurgeMessagesRequest>>> = Rc::default();
        let heard = asked.clone();
        let purger: Purger = Rc::new(move |request, answer, cx| {
            heard.borrow_mut().push(request);
            answer(Ok(3), cx);
        });
        let form = cx.update(|window, cx| {
            let (dialog, form) = open_purge_dialog("general", Vec::new(), purger, window, cx);
            let subscription = cx.subscribe(&form, |_, Purged(_): &Purged, _| {});
            view.update(cx, |view, cx| {
                view.confirmation = Some((dialog, subscription));
                cx.notify();
            });
            form
        });
        cx.run_until_parked();
        wait_for_preview(cx);
        for hours in [1, 24] {
            form.update(cx, |form, cx| {
                form.period_hours = hours;
                form.refresh_preview(cx);
            });
            wait_for_preview(cx);
        }
        let periods: Vec<bool> = asked
            .borrow()
            .iter()
            .map(|request| request.newer_than_unix_milliseconds.is_some())
            .collect();
        assert_eq!(periods, [false, true, true], "each period is counted");
    }

    #[gpui::test]
    fn the_dialog_previews_refuses_an_unknown_author_and_purges_with_the_filters(
        cx: &mut TestAppContext,
    ) {
        let (view, _session, cx) = open_general(cx, Vec::new(), None);
        let asked: Rc<RefCell<Vec<PurgeMessagesRequest>>> = Rc::default();
        let heard = asked.clone();
        let purger: Purger = Rc::new(move |request, answer, cx| {
            let count = if request.dry_run { 7 } else { 3 };
            heard.borrow_mut().push(request);
            answer(Ok(count), cx);
        });
        let counts_heard: Rc<RefCell<Vec<u32>>> = Rc::default();
        let (dialog, form) = cx.update(|window, cx| {
            let (dialog, form) = open_purge_dialog("general", vec![spammer()], purger, window, cx);
            let heard = counts_heard.clone();
            let subscription = cx.subscribe(&form, move |_, Purged(count): &Purged, _| {
                heard.borrow_mut().push(*count);
            });
            // Drawn in the slot the conversation gives its dialogs, so its fields take input.
            view.update(cx, |view, cx| {
                view.confirmation = Some((dialog.clone(), subscription));
                cx.notify();
            });
            (dialog, form)
        });
        cx.run_until_parked();
        assert_eq!(
            form.read_with(cx, |form, _| form.preview()),
            Preview::Counting
        );
        wait_for_preview(cx);
        assert_eq!(
            form.read_with(cx, |form, _| form.preview()),
            Preview::Count(7)
        );
        assert_eq!(
            asked.borrow().first(),
            Some(&PurgeMessagesRequest {
                limit: 50,
                dry_run: true,
                ..PurgeMessagesRequest::default()
            })
        );

        type_in(&form, |form| &form.author, "nobody", cx);
        wait_for_preview(cx);
        assert_eq!(
            form.read_with(cx, |form, _| form.preview()),
            Preview::Hidden
        );
        cx.update(|_, cx| dialog.update(cx, ModalDialog::submit_now));
        cx.run_until_parked();
        assert_eq!(asked.borrow().len(), 1, "an unknown author asks nothing");
        assert!(counts_heard.borrow().is_empty());

        cx.update(|window, cx| {
            let author = form.read(cx).author.clone();
            author.update(cx, |author, cx| author.set_value("", window, cx));
        });
        type_in(&form, |form| &form.author, "@Spammer", cx);
        wait_for_preview(cx);
        cx.update(|_, cx| dialog.update(cx, ModalDialog::submit_now));
        cx.run_until_parked();
        let asked = asked.borrow();
        assert_eq!(asked.len(), 3, "one more preview, then the purge");
        assert_eq!(
            asked.last(),
            Some(&PurgeMessagesRequest {
                limit: 50,
                author_id: Some(Snowflake::from_raw(SPAMMER)),
                dry_run: false,
                ..PurgeMessagesRequest::default()
            })
        );
        assert_eq!(*counts_heard.borrow(), [3]);
        assert!(!dialog.read_with(cx, |dialog, _| dialog.is_busy()));
    }
}
