//! The cards a message may carry instead of text (DESIGN.md §5.4): `PollCard.svelte` (ADR-0043,
//! docs/design/web-polls.md), `ChecklistCard.svelte` and `ProgressBarCard.svelte` (ADR-0047,
//! docs/design/web-checklists-and-progress.md), on the raised card of the owner's validated Soft
//! Anime mockup 6A (`message_card`): an icon in a round before the title, answers and tasks as
//! pills with round marks, actions as dark pills, so the three read as one family. They draw what they are given and say what the
//! reader did through callbacks; the conversation view owns the requests and the state that
//! changes a card's height (results shown, a checklist being edited). A role menu (ADR-0069) is
//! one more card of the family: role pills that wrap, taken ones apricot on their lip.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt as _, AnyElement, AnyView, App, Bounds, ContentMask, ElementId, Entity,
    FocusHandle, FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent, KeyUpEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, PathBuilder,
    Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled as _, Toggled,
    Transformation, Window, canvas, div, point, prelude::FluentBuilder as _, px, relative,
};
use gpui_base::motion::{Transition, transition};
use mellow_client_core::shared_logic::custom_emoji::ReactionAppearance;
use mellow_client_core::shared_logic::poll_view::{
    PollTimeLeft, PollTimeUnit, poll_end_unix_milliseconds, poll_results, poll_time_left,
};
use mellow_client_core::shared_logic::role_menu_form::{
    can_manage_role_menu_here, can_press_role_option,
};
use mellow_client_core::shared_logic::server_settings::NO_ROLE_COLOR;
use mellow_client_core::state::{checklist_progress, is_poll_ended, progress_percent};
use mellow_protocol::{Checklist, Poll, ProgressBar, RoleMenu, RoleMenuMode, Snowflake};

use super::message_card::{accent_chip, card_heading, chip, raised_card};
use super::reactions::reaction_emoji;
use super::time::{full_timestamp_label, local_date_time};
use crate::components::{
    ActivationHandler, Button, ButtonSize, ButtonVariant, LOOPING_ANIMATION_FRAMES_PER_SECOND,
    Tooltip, child_id, colour_transition, easing, focus_ring, icon, inset_focus_ring,
    is_focus_visible, lip_shadow, polite_live_region, remembered_focus_handle, remembered_hover,
    with_type,
};
use crate::i18n::catalogue::MinutesOrHoursOrDays;
use crate::i18n::{Strings, strings};
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_CHANNEL_DRAG_START_DISTANCE, COMPONENT_CHECKLIST_HEADER_GAP,
    COMPONENT_CHECKLIST_MARK_BORDER_WIDTH, COMPONENT_CHECKLIST_MARK_GLYPH_SIZE,
    COMPONENT_CHECKLIST_MARK_LIP_HEIGHT, COMPONENT_CHECKLIST_MARK_SIZE,
    COMPONENT_CHECKLIST_MAX_WIDTH, COMPONENT_CHECKLIST_ROW_GAP, COMPONENT_CHECKLIST_ROW_INNER_GAP,
    COMPONENT_CHECKLIST_ROW_MIN_HEIGHT, COMPONENT_CHECKLIST_ROW_PADDING_BLOCK,
    COMPONENT_CHECKLIST_ROW_PADDING_END, COMPONENT_CHECKLIST_ROW_PADDING_INLINE,
    COMPONENT_CHECKLIST_ROW_RADIUS, COMPONENT_MESSAGE_CARD_CHIP_ICON_SIZE,
    COMPONENT_MESSAGE_CARD_DISC_SIZE, COMPONENT_MESSAGE_CARD_WELL_INSET_HEIGHT,
    COMPONENT_POLL_ANSWER_BORDER_WIDTH, COMPONENT_POLL_ANSWER_GAP, COMPONENT_POLL_ANSWER_INNER_GAP,
    COMPONENT_POLL_ANSWER_MIN_HEIGHT, COMPONENT_POLL_ANSWER_PADDING_BLOCK,
    COMPONENT_POLL_ANSWER_PADDING_INLINE, COMPONENT_POLL_ANSWER_RADIUS,
    COMPONENT_POLL_COUNT_MIN_WIDTH, COMPONENT_POLL_FOOTER_GAP, COMPONENT_POLL_HEADER_GAP,
    COMPONENT_POLL_LEADER_ICON_SIZE, COMPONENT_POLL_MARK_BORDER_WIDTH,
    COMPONENT_POLL_MARK_GLYPH_SIZE, COMPONENT_POLL_MARK_SIZE, COMPONENT_POLL_MAX_WIDTH,
    COMPONENT_PROGRESS_BAR_FILL_LIP_HEIGHT, COMPONENT_PROGRESS_BAR_FILL_STRIPE_WIDTH,
    COMPONENT_PROGRESS_BAR_KNOB_DRAG_SCALE, COMPONENT_PROGRESS_BAR_KNOB_ICON_SIZE,
    COMPONENT_PROGRESS_BAR_KNOB_LIP_HEIGHT, COMPONENT_PROGRESS_BAR_KNOB_SIZE,
    COMPONENT_PROGRESS_BAR_KNOB_WIGGLE_ANGLE, COMPONENT_PROGRESS_BAR_KNOB_WIGGLE_DURATION,
    COMPONENT_PROGRESS_BAR_STRIPE_DURATION, COMPONENT_PROGRESS_BAR_TRACK_HEIGHT,
    COMPONENT_ROLE_MENU_EMOJI_SIZE, COMPONENT_ROLE_MENU_MARK_GLYPH_SIZE,
    COMPONENT_ROLE_MENU_MARK_SIZE, COMPONENT_ROLE_MENU_MAX_WIDTH,
    COMPONENT_ROLE_MENU_OPTION_DISABLED_OPACITY, COMPONENT_ROLE_MENU_OPTION_INNER_GAP,
    COMPONENT_ROLE_MENU_OPTION_LIP_HEIGHT, COMPONENT_ROLE_MENU_OPTION_MIN_HEIGHT,
    COMPONENT_ROLE_MENU_OPTION_PADDING_BLOCK, COMPONENT_ROLE_MENU_OPTION_PADDING_INLINE_END,
    COMPONENT_ROLE_MENU_OPTION_PADDING_INLINE_START, COMPONENT_ROLE_MENU_OPTION_RADIUS,
    COMPONENT_ROLE_MENU_OPTIONS_GAP, MOTION_DURATION_SETTLE, MOTION_DURATION_SLOW,
    MOTION_EASING_SETTLE, MOTION_EASING_STANDARD, RADIUS_FULL, SPACE_3XS, SPACE_XS, TYPE_BODY,
    TYPE_BODY_SM, TYPE_MESSAGE,
};
use crate::theme::{animation_duration, color, delay, length, theme};

/// Runs with an answer's or item's id.
pub type CardItemHandler = Arc<dyn Fn(u32, &mut Window, &mut App) + 'static>;

/// The raised card every card stands on, `max_width` at most.
fn card_frame(
    id: ElementId,
    label: SharedString,
    max_width: f32,
    window: &Window,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    raised_card(id, label, window, cx)
        .mt(length(SPACE_3XS))
        .max_w(length(max_width))
}

/// An action under a card ("Remove vote", "Show results", "Edit list", "Update"): a dark pill on
/// its lip, with its icon when it has one.
fn pill_button(
    id: ElementId,
    glyph: Option<IconName>,
    label: SharedString,
    on_click: ActivationHandler,
) -> AnyElement {
    Button::new(id, label)
        .variant(ButtonVariant::Dark)
        .size(ButtonSize::Small)
        .when_some(glyph, |button, glyph| {
            button.leading_icon(glyph, COMPONENT_CHECKLIST_MARK_GLYPH_SIZE)
        })
        .on_click(move |window, cx| on_click(window, cx))
        .into_any_element()
}

/// An answer's round knob: a hollow ring until chosen, then apricot with a check (single or
/// several answers alike, as the mockup's 6A).
fn mark(is_checked: bool, cx: &App) -> impl IntoElement {
    let tokens = theme(cx);
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(length(COMPONENT_POLL_MARK_SIZE))
        .rounded_full()
        .map(|mark| {
            if is_checked {
                mark.bg(color(tokens.component_poll_mark_checked))
                    .child(icon(
                        IconName::Check,
                        COMPONENT_POLL_MARK_GLYPH_SIZE,
                        color(tokens.component_poll_mark_glyph),
                    ))
            } else {
                mark.bg(color(tokens.component_poll_mark_background))
                    .border(length(COMPONENT_POLL_MARK_BORDER_WIDTH))
                    .border_color(color(tokens.component_poll_mark_border))
            }
        })
}

/// Marks a control inert for screen readers (the web's `aria-disabled`).
fn inert_for_screen_readers<E: StatefulInteractiveElement>(element: E, is_inert: bool) -> E {
    if is_inert {
        element.a11y_synthetic_children(|subtree| subtree.parent_node().set_disabled())
    } else {
        element
    }
}

/// "Ends in 3 hours", "Ended": the time left as the footer says it.
#[must_use]
pub fn poll_time_left_label(time_left: PollTimeLeft, catalogue: Strings) -> String {
    let polls = catalogue.polls();
    match time_left {
        PollTimeLeft::Ended => polls.ended().to_owned(),
        PollTimeLeft::LessThanAMinute => polls.ends_in_less_than_a_minute().to_owned(),
        PollTimeLeft::Left { unit, amount } => {
            let unit = match unit {
                PollTimeUnit::Minutes => MinutesOrHoursOrDays::Minutes,
                PollTimeUnit::Hours => MinutesOrHoursOrDays::Hours,
                PollTimeUnit::Days => MinutesOrHoursOrDays::Days,
            };
            polls.ends_in(unit, i64::try_from(amount).unwrap_or(i64::MAX))
        }
    }
}

// ---- Poll ----------------------------------------------------------------------------------

/// A poll in a message: the question, one row per answer and a footer. Results stay hidden until
/// the reader votes, asks to see them, or the poll ends; then each row fills from its leading side.
#[derive(IntoElement)]
pub struct PollCard {
    id: ElementId,
    poll: Poll,
    now_unix_milliseconds: u64,
    /// Still in the outbox: shown as it will arrive, nothing to press yet.
    is_pending: bool,
    /// Whoever reads a server channel, or writes in a conversation (ADR-0043).
    can_vote: bool,
    /// "Show results" was pressed.
    are_results_revealed: bool,
    on_choose: Option<CardItemHandler>,
    on_remove_vote: Option<ActivationHandler>,
    on_toggle_results: Option<ActivationHandler>,
    on_view_voters: Option<CardItemHandler>,
}

impl PollCard {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, poll: Poll, now_unix_milliseconds: u64) -> Self {
        Self {
            id: id.into(),
            poll,
            now_unix_milliseconds,
            is_pending: false,
            can_vote: false,
            are_results_revealed: false,
            on_choose: None,
            on_remove_vote: None,
            on_toggle_results: None,
            on_view_voters: None,
        }
    }

    #[must_use]
    pub fn pending(mut self, is_pending: bool) -> Self {
        self.is_pending = is_pending;
        self
    }

    #[must_use]
    pub fn can_vote(mut self, can_vote: bool) -> Self {
        self.can_vote = can_vote;
        self
    }

    #[must_use]
    pub fn results_revealed(mut self, are_revealed: bool) -> Self {
        self.are_results_revealed = are_revealed;
        self
    }

    #[must_use]
    pub fn on_choose(mut self, handler: impl Fn(u32, &mut Window, &mut App) + 'static) -> Self {
        self.on_choose = Some(Arc::new(handler));
        self
    }

    #[must_use]
    pub fn on_remove_vote(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_remove_vote = Some(Arc::new(handler));
        self
    }

    #[must_use]
    pub fn on_toggle_results(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_toggle_results = Some(Arc::new(handler));
        self
    }

    #[must_use]
    pub fn on_view_voters(
        mut self,
        handler: impl Fn(u32, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_view_voters = Some(Arc::new(handler));
        self
    }
}

impl RenderOnce for PollCard {
    #[allow(clippy::too_many_lines)] // One card, in the order it is drawn, as the web's markup.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let polls = catalogue.polls();
        let poll = &self.poll;
        let id = self.id;
        let results = poll_results(poll);
        let is_ended = is_poll_ended(poll, self.now_unix_milliseconds);
        let can_vote_now = self.can_vote && !self.is_pending && !is_ended;
        let are_results_shown =
            !self.is_pending && (is_ended || results.has_reader_voted || self.are_results_revealed);
        let is_multiple = poll.allows_multiple_answers;
        // A radio group is one Tab stop: the checked answer, else the first.
        let tab_stop_answer_id = poll
            .answers
            .iter()
            .find(|answer| answer.me_voted)
            .or(poll.answers.first())
            .map(|answer| answer.id);
        let answer_handles: Vec<FocusHandle> = poll
            .answers
            .iter()
            .map(|answer| {
                let focus_id = ElementId::NamedChild(
                    Arc::new(id.clone()),
                    SharedString::from(format!("answer-focus-{}", answer.id)),
                );
                window
                    .use_keyed_state(focus_id, cx, |_, cx| cx.focus_handle())
                    .read(cx)
                    .clone()
                    .tab_stop(is_multiple || Some(answer.id) == tab_stop_answer_id)
            })
            .collect();
        let bar_motion = Transition::new(animation_duration(MOTION_DURATION_SLOW, cx))
            .easing(easing(MOTION_EASING_STANDARD));

        let rows: Vec<AnyElement> =
            results
                .answers
                .iter()
                .zip(&answer_handles)
                .map(|(result, focus_handle)| {
                    let answer = result.answer;
                    let answer_id = answer.id;
                    let row_id = ElementId::NamedChild(
                        Arc::new(id.clone()),
                        SharedString::from(format!("answer-{answer_id}")),
                    );
                    let is_winner = is_ended && result.is_leading;
                    let hover = remembered_hover(&row_id, window, cx);
                    let background = colour_transition(
                        child_id(&row_id, "background"),
                        color(if can_vote_now && !answer.me_voted && *hover.read(cx) {
                            tokens.component_checklist_row_background_hover
                        } else {
                            tokens.component_poll_answer_background
                        }),
                        window,
                        cx,
                    );
                    // Grows from nothing when results appear, then follows each vote.
                    #[allow(clippy::cast_precision_loss)] // A percentage, at most 100.
                    let share = transition(
                        child_id(&row_id, "bar"),
                        if are_results_shown {
                            result.percent as f32 / 100.0
                        } else {
                            0.0
                        },
                        bar_motion.clone(),
                        window,
                        cx,
                    );
                    let results_sentence = polls
                        .answer_results(i64::from(answer.vote_count), i64::from(result.percent));
                    let mut spoken_name = answer.text.clone();
                    if is_winner {
                        spoken_name = format!("{spoken_name}, {}", polls.winner());
                    }
                    let on_choose = self.on_choose.clone().filter(|_| can_vote_now);
                    let is_ring_shown = is_focus_visible(focus_handle, window);
                    let choice = div()
                        .id(child_id(&row_id, "choice"))
                        .role(if is_multiple {
                            Role::CheckBox
                        } else {
                            Role::RadioButton
                        })
                        .aria_label(spoken_name)
                        .aria_toggled(if answer.me_voted {
                            Toggled::True
                        } else {
                            Toggled::False
                        })
                        .when(are_results_shown, |choice| {
                            choice.aria_description(results_sentence.clone())
                        })
                        .track_focus(focus_handle)
                        .relative()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(length(COMPONENT_POLL_ANSWER_INNER_GAP))
                        .pl(length(COMPONENT_POLL_ANSWER_PADDING_BLOCK))
                        .pr(length(COMPONENT_POLL_ANSWER_PADDING_INLINE))
                        .py(length(COMPONENT_POLL_ANSWER_PADDING_BLOCK))
                        .when(can_vote_now, gpui::Styled::cursor_pointer)
                        .on_click(move |_, window, cx| {
                            if let Some(on_choose) = &on_choose {
                                on_choose(answer_id, window, cx);
                            }
                        })
                        .child(mark(answer.me_voted, cx))
                        .child(
                            with_type(div(), TYPE_MESSAGE)
                                .min_w_0()
                                .font_weight(if is_winner {
                                    FontWeight::EXTRA_BOLD
                                } else {
                                    FontWeight::BOLD
                                })
                                .text_color(color(tokens.component_poll_answer_text))
                                .child(answer.text.clone()),
                        )
                        .when(is_winner, |choice| {
                            choice.child(icon(
                                IconName::Crown,
                                COMPONENT_POLL_LEADER_ICON_SIZE,
                                color(tokens.component_poll_leader_icon),
                            ))
                        })
                        .when(is_ring_shown, |choice| {
                            choice.child(inset_focus_ring(COMPONENT_POLL_ANSWER_RADIUS, cx))
                        });
                    let choice = inert_for_screen_readers(choice, !can_vote_now);
                    let figures = |column: gpui::Div| {
                        column
                            .flex()
                            .flex_none()
                            .flex_col()
                            .items_end()
                            .justify_center()
                            .min_w(length(COMPONENT_POLL_COUNT_MIN_WIDTH))
                            .px(length(COMPONENT_POLL_ANSWER_PADDING_INLINE))
                            .child(
                                with_type(div(), TYPE_BODY_SM)
                                    .text_color(color(tokens.component_poll_count_text))
                                    .child(polls.votes(i64::from(answer.vote_count))),
                            )
                            .child(
                                with_type(div(), TYPE_BODY)
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(color(tokens.component_poll_percent_text))
                                    .child(polls.percent(i64::from(result.percent))),
                            )
                    };
                    let results_column: Option<AnyElement> = are_results_shown.then(|| match self
                        .on_view_voters
                        .clone()
                        .filter(|_| answer.vote_count > 0)
                    {
                        Some(on_view_voters) => {
                            let voters_id = child_id(&row_id, "voters");
                            let voters_focus = remembered_focus_handle(&voters_id, window, cx);
                            let voters_hover = remembered_hover(&voters_id, window, cx);
                            let is_voters_ring_shown = is_focus_visible(&voters_focus, window);
                            figures(div())
                                .id(voters_id)
                                .role(Role::Button)
                                .aria_label(format!(
                                    "{results_sentence}{}",
                                    polls.see_voters(&answer.text)
                                ))
                                .track_focus(&voters_focus)
                                .relative()
                                .rounded(length(COMPONENT_POLL_ANSWER_RADIUS))
                                .cursor_pointer()
                                .when(*voters_hover.read(cx), gpui::Styled::underline)
                                .on_hover(move |is_hovered, _, cx| {
                                    voters_hover.update(cx, |remembered, cx| {
                                        *remembered = *is_hovered;
                                        cx.notify();
                                    });
                                })
                                .on_click(move |_, window, cx| {
                                    on_view_voters(answer_id, window, cx);
                                })
                                .when(is_voters_ring_shown, |column| {
                                    column.child(inset_focus_ring(COMPONENT_POLL_ANSWER_RADIUS, cx))
                                })
                                .into_any_element()
                        }
                        None => figures(div()).relative().into_any_element(),
                    });
                    let bar_fill: Hsla = color(if answer.me_voted {
                        tokens.component_poll_bar_mine
                    } else {
                        tokens.component_poll_bar
                    });
                    div()
                        .id(row_id)
                        .relative()
                        .flex()
                        .items_stretch()
                        .min_h(length(COMPONENT_POLL_ANSWER_MIN_HEIGHT))
                        .overflow_hidden()
                        .rounded(length(COMPONENT_POLL_ANSWER_RADIUS))
                        .bg(background)
                        .on_hover(move |is_hovered, _, cx| {
                            hover.update(cx, |remembered, cx| {
                                *remembered = *is_hovered;
                                cx.notify();
                            });
                        })
                        .when(share > 0.0, |row| {
                            row.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left_0()
                                    .w(relative(share))
                                    .rounded(length(COMPONENT_POLL_ANSWER_RADIUS))
                                    .bg(bar_fill),
                            )
                        })
                        .child(choice)
                        .children(results_column)
                        // The reader's answer is ringed in apricot, over its fill, inside its pill.
                        .when(answer.me_voted, |row| {
                            row.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded(length(COMPONENT_POLL_ANSWER_RADIUS))
                                    .border(length(COMPONENT_POLL_ANSWER_BORDER_WIDTH))
                                    .border_color(color(tokens.component_poll_answer_border_mine)),
                            )
                        })
                        .into_any_element()
                })
                .collect();

        // Arrows move between a single choice's answers without voting: a vote is a request, so
        // Space or Enter casts it.
        let arrow_handles = answer_handles;
        let answers = div()
            .id(child_id(&id, "answers"))
            .role(if is_multiple {
                Role::Group
            } else {
                Role::RadioGroup
            })
            .aria_label(poll.question.clone())
            .when(!is_ended, |group| {
                group.aria_description(if is_multiple {
                    polls.choose_several()
                } else {
                    polls.choose_one()
                })
            })
            .flex()
            .flex_col()
            .gap(length(COMPONENT_POLL_ANSWER_GAP))
            .when(!is_multiple, |group| {
                group.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.modifiers.modified() {
                        return;
                    }
                    let step: isize = match event.keystroke.key.as_str() {
                        "down" | "right" => 1,
                        "up" | "left" => -1,
                        _ => return,
                    };
                    // The voters buttons sit in the group too: arrows there keep their meaning.
                    let Some(current) = arrow_handles
                        .iter()
                        .position(|handle| handle.is_focused(window))
                    else {
                        return;
                    };
                    cx.stop_propagation();
                    let count = arrow_handles.len().cast_signed();
                    let next = (current.cast_signed() + step)
                        .rem_euclid(count)
                        .cast_unsigned();
                    if let Some(handle) = arrow_handles.get(next) {
                        window.focus(handle, cx);
                    }
                })
            })
            .children(rows);

        let end = poll_end_unix_milliseconds(poll);
        let end_label = full_timestamp_label(local_date_time(end), catalogue);
        let end_tooltip: SharedString = if is_ended {
            polls.ended_at(&end_label)
        } else {
            polls.ends_at(&end_label)
        }
        .into();
        let footer_text = format!(
            "{} · {}",
            polls.votes(i64::from(results.total_votes)),
            poll_time_left_label(poll_time_left(poll, self.now_unix_milliseconds), catalogue)
        );
        let footer_action: Option<AnyElement> = if self.is_pending || is_ended {
            None
        } else if results.has_reader_voted {
            self.on_remove_vote
                .filter(|_| self.can_vote)
                .map(|on_remove| {
                    pill_button(
                        child_id(&id, "remove-vote"),
                        None,
                        polls.remove_vote().into(),
                        on_remove,
                    )
                })
        } else {
            self.on_toggle_results.map(|on_toggle| {
                let label = if self.are_results_revealed {
                    polls.hide_results()
                } else {
                    polls.show_results()
                };
                pill_button(child_id(&id, "results"), None, label.into(), on_toggle)
            })
        };

        card_frame(
            id.clone(),
            poll.question.clone().into(),
            COMPONENT_POLL_MAX_WIDTH,
            window,
            cx,
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(length(COMPONENT_POLL_HEADER_GAP))
                .child(card_heading(
                    IconName::ChartBarHorizontal,
                    poll.question.clone().into(),
                    None,
                    cx,
                ))
                .when(!is_ended, |header| {
                    header.child(
                        with_type(div(), TYPE_BODY_SM)
                            .pl(length(
                                COMPONENT_MESSAGE_CARD_DISC_SIZE + COMPONENT_CHECKLIST_HEADER_GAP,
                            ))
                            .text_color(color(tokens.component_poll_hint_text))
                            .child(if is_multiple {
                                polls.choose_several()
                            } else {
                                polls.choose_one()
                            }),
                    )
                }),
        )
        .child(answers)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_x(length(COMPONENT_POLL_FOOTER_GAP))
                .child(
                    with_type(div(), TYPE_BODY_SM)
                        .id(child_id(&id, "time-left"))
                        .pl(length(COMPONENT_POLL_ANSWER_PADDING_BLOCK))
                        .text_color(color(tokens.component_poll_footer_text))
                        .tooltip(move |_, cx| Tooltip::view(end_tooltip.clone(), cx))
                        .tooltip_show_delay(Tooltip::show_delay())
                        .child(footer_text),
                )
                .children(footer_action),
        )
    }
}

impl std::fmt::Debug for PollCard {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PollCard")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

// ---- Checklist -----------------------------------------------------------------------------

/// Who ticked an item and when: "Chloé · Today at 14:32" under it, and the full sentence for
/// screen readers ("Ticked by Chloé, Sunday, November 15, 2026 at 14:32").
#[derive(Debug, Clone)]
pub struct ChecklistTickLabels {
    pub name: String,
    pub when: String,
    pub sentence: String,
}

/// A checklist in a message (redesigned 2026-11-15): the title and its segmented level, then one
/// borderless row per item, a large box and its text, with who ticked it and when. Its author and
/// moderators switch it to editing, where `editor` (the conversation's field rows) replaces the
/// rows.
#[derive(IntoElement)]
#[allow(clippy::struct_excessive_bools)] // One flag per state and right, as the web's props.
pub struct ChecklistCard {
    id: ElementId,
    checklist: Checklist,
    /// One per item, `None` while not ticked.
    ticked_by: Vec<Option<ChecklistTickLabels>>,
    is_pending: bool,
    can_tick: bool,
    can_write: bool,
    can_edit: bool,
    editor: Option<AnyView>,
    on_toggle: Option<CardItemHandler>,
    on_edit: Option<ActivationHandler>,
}

impl ChecklistCard {
    #[must_use]
    pub fn new(
        id: impl Into<ElementId>,
        checklist: Checklist,
        ticked_by: Vec<Option<ChecklistTickLabels>>,
    ) -> Self {
        Self {
            id: id.into(),
            checklist,
            ticked_by,
            is_pending: false,
            can_tick: false,
            can_write: true,
            can_edit: false,
            editor: None,
            on_toggle: None,
            on_edit: None,
        }
    }

    #[must_use]
    pub fn pending(mut self, is_pending: bool) -> Self {
        self.is_pending = is_pending;
        self
    }

    #[must_use]
    pub fn can_tick(mut self, can_tick: bool) -> Self {
        self.can_tick = can_tick;
        self
    }

    /// Whether the reader may write here: says why the boxes are inert when they are.
    #[must_use]
    pub fn can_write(mut self, can_write: bool) -> Self {
        self.can_write = can_write;
        self
    }

    #[must_use]
    pub fn can_edit(mut self, can_edit: bool) -> Self {
        self.can_edit = can_edit;
        self
    }

    /// Shown instead of the rows while the list is edited.
    #[must_use]
    pub fn editor(mut self, editor: Option<AnyView>) -> Self {
        self.editor = editor;
        self
    }

    #[must_use]
    pub fn on_toggle(mut self, handler: impl Fn(u32, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Arc::new(handler));
        self
    }

    /// "Edit list", or "Done" while editing.
    #[must_use]
    pub fn on_edit(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_edit = Some(Arc::new(handler));
        self
    }
}

/// The round box of a task: a hollow ring that brightens under the pointer, or green on its lip
/// with a white check, the check growing in when it is ticked. `transition` adopts its first value
/// at once, so a page of history appears with its checks already in place.
fn checklist_box(
    row_id: &ElementId,
    is_checked: bool,
    is_hovered: bool,
    can_tick: bool,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Div {
    let tokens = theme(cx);
    let checked = color(tokens.component_checklist_mark_checked);
    let border = if is_checked {
        checked
    } else if !can_tick {
        color(tokens.component_checklist_mark_border_inert)
    } else if is_hovered {
        color(tokens.component_checklist_mark_border_hover)
    } else {
        color(tokens.component_checklist_mark_border)
    };
    let fill = if is_checked {
        checked
    } else {
        color(tokens.component_checklist_mark_background)
    };
    let glyph_size = transition(
        child_id(row_id, "glyph"),
        if is_checked {
            COMPONENT_CHECKLIST_MARK_GLYPH_SIZE
        } else {
            0.0
        },
        Transition::new(animation_duration(MOTION_DURATION_SETTLE, cx))
            .easing(easing(MOTION_EASING_SETTLE)),
        window,
        cx,
    );
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(length(COMPONENT_CHECKLIST_MARK_SIZE))
        .rounded_full()
        .border(length(COMPONENT_CHECKLIST_MARK_BORDER_WIDTH))
        .border_color(colour_transition(
            child_id(row_id, "box-border"),
            border,
            window,
            cx,
        ))
        .bg(colour_transition(
            child_id(row_id, "box-fill"),
            fill,
            window,
            cx,
        ))
        .when(is_checked, |mark| {
            mark.shadow(lip_shadow(
                color(tokens.component_checklist_mark_checked_lip),
                COMPONENT_CHECKLIST_MARK_LIP_HEIGHT,
                window.rem_size(),
            ))
        })
        .when(glyph_size > 0.5, |mark| {
            mark.child(icon(
                IconName::Check,
                glyph_size,
                color(tokens.component_checklist_mark_glyph),
            ))
        })
}

impl RenderOnce for ChecklistCard {
    #[allow(clippy::too_many_lines)] // One card, in the order it is drawn, as the web's markup.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let words = catalogue.checklists();
        let id = self.id;
        let progress = checklist_progress(&self.checklist);
        let (done, total) = (
            u32::try_from(progress.done).unwrap_or(u32::MAX),
            u32::try_from(progress.total).unwrap_or(u32::MAX),
        );
        let is_all_done = total > 0 && done == total;
        let can_tick_now = self.can_tick && !self.is_pending;
        let title: SharedString = self.checklist.title.clone().into();

        let rows: Vec<AnyElement> = self
            .checklist
            .items
            .iter()
            // A pending card has no labels yet: its items still get their rows.
            .zip(self.ticked_by.into_iter().chain(std::iter::repeat(None)))
            .map(|(item, ticked_by)| {
                let item_id = item.id;
                let row_id = ElementId::NamedChild(
                    Arc::new(id.clone()),
                    SharedString::from(format!("item-{item_id}")),
                );
                let is_checked = item.checked.is_some();
                let focus_handle = remembered_focus_handle(&row_id, window, cx);
                let hover = remembered_hover(&row_id, window, cx);
                let is_hovered = can_tick_now && *hover.read(cx);
                let on_toggle = self.on_toggle.clone().filter(|_| can_tick_now);
                let mark = checklist_box(&row_id, is_checked, is_hovered, can_tick_now, window, cx);
                let row_background = color(if is_hovered {
                    tokens.component_checklist_row_background_hover
                } else {
                    tokens.component_checklist_row_background
                });
                let row = div()
                    .id(row_id.clone())
                    .debug_selector(move || format!("checklist-row-{item_id}"))
                    .role(Role::CheckBox)
                    .aria_label(item.text.clone())
                    .aria_toggled(if is_checked {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .when_some(ticked_by.as_ref(), |row, ticked_by| {
                        row.aria_description(ticked_by.sentence.clone())
                    })
                    .track_focus(&focus_handle)
                    .relative()
                    .flex()
                    .items_start()
                    .gap(length(COMPONENT_CHECKLIST_ROW_INNER_GAP))
                    .min_h(length(COMPONENT_CHECKLIST_ROW_MIN_HEIGHT))
                    .pl(length(COMPONENT_CHECKLIST_ROW_PADDING_INLINE))
                    .pr(length(COMPONENT_CHECKLIST_ROW_PADDING_END))
                    .py(length(COMPONENT_CHECKLIST_ROW_PADDING_BLOCK))
                    .rounded(length(COMPONENT_CHECKLIST_ROW_RADIUS))
                    .bg(colour_transition(
                        child_id(&row_id, "background"),
                        row_background,
                        window,
                        cx,
                    ))
                    .when(can_tick_now, gpui::Styled::cursor_pointer)
                    .on_hover(move |is_hovered, _, cx| {
                        hover.update(cx, |remembered, cx| {
                            *remembered = *is_hovered;
                            cx.notify();
                        });
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(on_toggle) = &on_toggle {
                            on_toggle(item_id, window, cx);
                        }
                    })
                    .child(mark)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h(length(COMPONENT_CHECKLIST_MARK_SIZE))
                            .justify_center()
                            .child(
                                with_type(div(), TYPE_MESSAGE)
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(color(if is_checked {
                                        tokens.component_checklist_item_text_done
                                    } else {
                                        tokens.component_checklist_item_text
                                    }))
                                    .when(is_checked, gpui::Styled::line_through)
                                    .child(item.text.clone()),
                            )
                            .when_some(ticked_by, |text, ticked_by| {
                                text.child(
                                    with_type(div(), TYPE_BODY_SM)
                                        .flex()
                                        .flex_wrap()
                                        .text_color(color(tokens.component_checklist_meta_text))
                                        .child(
                                            div()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(color(
                                                    tokens.component_checklist_meta_name_text,
                                                ))
                                                .child(ticked_by.name),
                                        )
                                        .child(format!("\u{a0}· {}", ticked_by.when)),
                                )
                            }),
                    )
                    .when(is_focus_visible(&focus_handle, window), |row| {
                        row.child(inset_focus_ring(COMPONENT_CHECKLIST_ROW_RADIUS, cx))
                    });
                inert_for_screen_readers(row, !can_tick_now).into_any_element()
            })
            .collect();

        let is_editing = self.editor.is_some();
        let edit_button = (self.can_edit && !self.is_pending)
            .then_some(self.on_edit)
            .flatten()
            .map(|on_edit| {
                let (glyph, label) = if is_editing {
                    (IconName::Check, words.done_editing())
                } else {
                    (IconName::PencilSimple, words.edit())
                };
                pill_button(child_id(&id, "edit"), Some(glyph), label.into(), on_edit)
            });
        let can_write = self.can_write;
        let read_only_hint = (!self.can_tick && !self.is_pending).then(|| {
            with_type(div(), TYPE_BODY_SM)
                .debug_selector(move || {
                    if can_write {
                        "checklist-cannot-tick".to_owned()
                    } else {
                        "checklist-read-only".to_owned()
                    }
                })
                .text_color(color(tokens.component_checklist_footer_text))
                .child(if can_write {
                    words.cannot_tick()
                } else {
                    words.read_only()
                })
        });
        let has_footer = edit_button.is_some() || read_only_hint.is_some();

        // The list's level as a chip: "2/4", or "All done" once every item is ticked.
        let count_chip = chip(cx)
            .debug_selector(move || {
                if is_all_done {
                    "checklist-complete".to_owned()
                } else {
                    "checklist-count".to_owned()
                }
            })
            .map(|count| {
                if is_all_done {
                    count
                        .bg(color(tokens.component_checklist_done_chip_background))
                        .text_color(color(tokens.component_checklist_done_text))
                        .child(icon(
                            IconName::CheckCircle,
                            COMPONENT_MESSAGE_CARD_CHIP_ICON_SIZE,
                            color(tokens.component_checklist_done_text),
                        ))
                        .child(words.all_done())
                } else {
                    count.child(words.done(i64::from(done), i64::from(total)))
                }
            });
        let level = level(
            &child_id(&id, "level"),
            title.clone(),
            done,
            total,
            words.done_spoken(i64::from(done), i64::from(total)),
            count_chip.into_any_element(),
            false,
            window,
            cx,
        );
        card_frame(
            id.clone(),
            title.clone(),
            COMPONENT_CHECKLIST_MAX_WIDTH,
            window,
            cx,
        )
        .child(card_heading(IconName::ListChecks, title, Some(level), cx))
        .map(|card| match self.editor {
            Some(editor) => card.child(editor),
            None => card.child(
                div()
                    .id(child_id(&id, "items"))
                    .role(Role::List)
                    .flex()
                    .flex_col()
                    .gap(length(COMPONENT_CHECKLIST_ROW_GAP))
                    .children(rows),
            ),
        })
        .when(has_footer, |card| {
            card.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(length(SPACE_XS))
                    .children(read_only_hint)
                    .child(div().flex_1())
                    .children(edit_button),
            )
        })
    }
}

impl std::fmt::Debug for ChecklistCard {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ChecklistCard")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// A level the reader sees (`shown`: the checklist's chip, the progress bar's track) as a
/// `progressbar` named by its card's title, and a polite live region saying each new value once it
/// changes: screen readers do not announce a progress bar's new value on their own, and a page of
/// history stays quiet (the web's `liveAnnouncer`). A slider's level is said by the slider alone.
#[allow(clippy::too_many_arguments)] // The level's own arguments, plus the window.
fn level(
    id: &ElementId,
    label: SharedString,
    value: u32,
    maximum: u32,
    spoken: String,
    shown: AnyElement,
    is_slider: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let first_spoken = window.use_keyed_state(child_id(id, "first-spoken"), cx, {
        let spoken = spoken.clone();
        move |_, _| (spoken, false)
    });
    let has_changed = {
        let (first, has_changed) = first_spoken.read(cx);
        *has_changed || *first != spoken
    };
    if has_changed && !first_spoken.read(cx).1 {
        first_spoken.update(cx, |remembered, _| remembered.1 = true);
    }
    // A slider says its own new value: the region would say it twice.
    let announced: SharedString = if has_changed && !is_slider {
        spoken.clone().into()
    } else {
        SharedString::default()
    };
    div()
        .flex()
        .flex_col()
        .child(if is_slider {
            // The knob is the slider and says the value itself.
            div().id(id.clone()).child(shown)
        } else {
            div()
                .id(id.clone())
                .role(Role::ProgressIndicator)
                .aria_label(label)
                .aria_value(SharedString::from(spoken))
                .aria_numeric_value(f64::from(value))
                .aria_min_numeric_value(0.0)
                .aria_max_numeric_value(f64::from(maximum))
                .child(shown)
        })
        .child(polite_live_region(child_id(id, "announcement"), announced))
        .into_any_element()
}

/// The diagonal stripes of a progress bar's fill, on its straight stretch between the round ends,
/// slid `shift` (0 to 1) of a stripe pair along it.
fn paint_stripes(bounds: Bounds<Pixels>, stripe: Hsla, shift: f32, window: &mut Window) {
    let height = bounds.size.height;
    let radius = height / 2.0;
    let width = px(COMPONENT_PROGRESS_BAR_FILL_STRIPE_WIDTH);
    if bounds.size.width <= height {
        return;
    }
    // CSS's `120deg`: each stripe leans 30° from the vertical.
    let lean = height * 0.577;
    let straight = Bounds::from_corners(
        bounds.origin + point(radius, px(0.0)),
        bounds.bottom_right() - point(radius, px(0.0)),
    );
    window.with_content_mask(Some(ContentMask { bounds: straight }), |window| {
        let mut left = bounds.left() - lean - width * 2.0 + width * 2.0 * shift;
        while left < bounds.right() {
            let mut builder = PathBuilder::fill();
            builder.move_to(point(left, bounds.bottom()));
            builder.line_to(point(left + width, bounds.bottom()));
            builder.line_to(point(left + width + lean, bounds.top()));
            builder.line_to(point(left + lean, bounds.top()));
            builder.close();
            // A malformed path cannot come from these points; drawing nothing is harmless.
            if let Ok(path) = builder.build() {
                window.paint_path(path, stripe);
            }
            left += width * 2.0;
        }
    });
}

/// The fill's stripes, slid `shift` (0 to 1) of a stripe pair along it.
fn stripes(stripe: Hsla, shift: f32) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| paint_stripes(bounds, stripe, shift, window),
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The knob's star, `phase` (0 to 1) through its sway a few degrees one way and back.
fn swaying_star(tint: Hsla, phase: f32) -> AnyElement {
    let sway = COMPONENT_PROGRESS_BAR_KNOB_WIGGLE_ANGLE.to_radians();
    // A smooth swing, upright at the start so a still star stands straight.
    let swing = (phase * std::f32::consts::TAU).sin();
    icon(IconName::Star, COMPONENT_PROGRESS_BAR_KNOB_ICON_SIZE, tint)
        .with_transformation(Transformation::rotate(gpui::radians(sway * swing)))
        .into_any_element()
}

/// How long a progress bar's stripes and star keep moving after its value changed.
const PROGRESS_BAR_MOTION_AFTER_CHANGE: Duration = Duration::from_secs(4);

/// When a progress bar's stripes slide and its star sways (owner, 2026-12-08): while its card is
/// pointed at or its knob dragged, and for `PROGRESS_BAR_MOTION_AFTER_CHANGE` after its value
/// changed. They are still otherwise, so a conversation showing bars draws nothing at rest (the
/// loop redraws the whole conversation, where the web's CSS loop costs nothing). Their clock only
/// runs while they move, so they start and stop where they stand, never jumping.
#[derive(Debug, Clone, Copy)]
struct ProgressMotion {
    value: u32,
    changed_at: Option<Instant>,
    /// The time moved before `moving_since`.
    moved: Duration,
    moving_since: Option<Instant>,
}

/// Whether the stripes and star move now, and how long they have moved in all.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct BarMotion {
    is_moving: bool,
    clock: Duration,
}

impl BarMotion {
    /// How far through a loop of `period` the clock stands, 0 to 1.
    fn phase(self, period: Duration) -> f32 {
        if period.is_zero() {
            return 0.0;
        }
        // Below 1 by construction.
        #[allow(clippy::cast_precision_loss)]
        let phase = (self.clock.as_nanos() % period.as_nanos()) as f32 / period.as_nanos() as f32;
        phase
    }
}

impl ProgressMotion {
    fn new(value: u32) -> Self {
        Self {
            value,
            changed_at: None,
            moved: Duration::ZERO,
            moving_since: None,
        }
    }

    /// Records the bar showing `value` at `now`, `is_held` while pointed at or dragged.
    fn advance(&mut self, value: u32, is_held: bool, now: Instant) -> BarMotion {
        if value != self.value {
            self.value = value;
            self.changed_at = Some(now);
        }
        let is_moving = is_held
            || self.changed_at.is_some_and(|changed_at| {
                now.saturating_duration_since(changed_at) < PROGRESS_BAR_MOTION_AFTER_CHANGE
            });
        match (is_moving, self.moving_since) {
            (true, None) => self.moving_since = Some(now),
            (false, Some(since)) => {
                self.moved += now.saturating_duration_since(since);
                self.moving_since = None;
            }
            _ => {}
        }
        BarMotion {
            is_moving,
            clock: self.moved
                + self
                    .moving_since
                    .map_or(Duration::ZERO, |since| now.saturating_duration_since(since)),
        }
    }
}

/// A progress bar's track (owner's validated Soft Anime mockup 6A): thick and hollow, an apricot
/// fill striped on the diagonal standing on its lip, and a round white knob with a star at the
/// fill's end, never past the track's ends. The fill follows each update; the stripes and star
/// move as `motion` says.
fn progress_track(
    id: &ElementId,
    percent: f32,
    slider: Option<KnobSlider>,
    motion: BarMotion,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let tokens = theme(cx);
    let share = transition(
        child_id(id, "share"),
        (percent / 100.0).clamp(0.0, 1.0),
        Transition::new(animation_duration(MOTION_DURATION_SLOW, cx))
            .easing(easing(MOTION_EASING_STANDARD)),
        window,
        cx,
    );
    let stripe = color(tokens.component_progress_bar_fill_stripe);
    let knob = COMPONENT_PROGRESS_BAR_KNOB_SIZE;
    let track = COMPONENT_PROGRESS_BAR_TRACK_HEIGHT;
    let rem = window.rem_size();
    let is_dragging = slider.as_ref().is_some_and(|slider| slider.is_dragging);
    // The knob follows the pointer at once while dragged, and grows a little.
    let share = if is_dragging {
        (percent / 100.0).clamp(0.0, 1.0)
    } else {
        share
    };
    let knob = if is_dragging {
        knob * COMPONENT_PROGRESS_BAR_KNOB_DRAG_SCALE
    } else {
        knob
    };
    let knob_element = div()
        .absolute()
        .top(length((track - knob) / 2.0))
        .left(relative(share))
        .ml(length(-knob * share))
        .size(length(knob))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(color(tokens.component_message_card_knob))
        .shadow(lip_shadow(
            color(tokens.component_message_card_knob_lip),
            COMPONENT_PROGRESS_BAR_KNOB_LIP_HEIGHT,
            rem,
        ))
        .child(swaying_star(
            color(tokens.component_progress_bar_knob_icon),
            motion.phase(delay(COMPONENT_PROGRESS_BAR_KNOB_WIGGLE_DURATION)),
        ));
    let knob_element = match slider {
        Some(slider) => slider.attach(knob_element, window, cx),
        None => knob_element.into_any_element(),
    };
    let track = div()
        .debug_selector(|| "progress-track".to_owned())
        .relative()
        .w_full()
        .my(length((knob - track) / 2.0))
        .h(length(track))
        .rounded_full()
        .bg(color(tokens.component_message_card_well_background))
        // Its top edge in shade, so it reads sunken.
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded_full()
                .border_t(length(COMPONENT_MESSAGE_CARD_WELL_INSET_HEIGHT))
                .border_color(color(tokens.component_message_card_well_inset)),
        )
        .when(share > 0.0, |bar| {
            bar.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(relative(share))
                    .rounded_full()
                    .bg(color(tokens.component_progress_bar_fill))
                    .shadow(lip_shadow(
                        color(tokens.component_progress_bar_fill_lip),
                        COMPONENT_PROGRESS_BAR_FILL_LIP_HEIGHT,
                        rem,
                    ))
                    .child(stripes(
                        stripe,
                        motion.phase(delay(COMPONENT_PROGRESS_BAR_STRIPE_DURATION)),
                    )),
            )
        })
        .child(
            // Centred on the fill's end, kept inside the track: its left edge travels the track
            // less the knob's width.
            div().absolute().inset_0().child(knob_element),
        );
    if !motion.is_moving {
        return track.into_any_element();
    }
    // Only asks for the next frames, capped as the app's other loops: each one reads the motion's
    // clock again.
    track
        .with_animation(
            child_id(id, "motion"),
            Animation::new(delay(COMPONENT_PROGRESS_BAR_STRIPE_DURATION))
                .repeat()
                .with_max_fps(LOOPING_ANIMATION_FRAMES_PER_SECOND),
            |track, _| track,
        )
        .into_any_element()
}

/// The value whose knob, `knob` wide, is centred at `x` on `track`: whole steps of the bar, 0 to
/// `maximum`. The knob's centre travels the track less its width, as `progress_track` places it.
fn value_at_knob_centre(x: Pixels, track: Bounds<Pixels>, knob: Pixels, maximum: u32) -> u32 {
    let travel = f32::from(track.size.width - knob);
    if travel <= 0.0 {
        return 0;
    }
    let share = (f32::from(x - track.origin.x - knob / 2.0) / travel).clamp(0.0, 1.0);
    // At most the bar's maximum.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let value = (share * maximum as f32).round() as u32;
    value.min(maximum)
}

/// Where the centre of `value`'s knob, `knob` wide, stands on `track`: `value_at_knob_centre`'s
/// inverse.
fn knob_centre_of_value(value: u32, track: Bounds<Pixels>, knob: Pixels, maximum: u32) -> Pixels {
    // A share of the bar, 0 to 1.
    #[allow(clippy::cast_precision_loss)]
    let share = if maximum == 0 {
        0.0
    } else {
        value.min(maximum) as f32 / maximum as f32
    };
    track.origin.x + knob / 2.0 + (track.size.width - knob) * share
}

/// The value after a key on the knob, or `None` for a key that does not move it: one step per
/// arrow, a tenth of the bar per page key.
fn value_after_key(key: &str, value: u32, maximum: u32) -> Option<u32> {
    // A tenth of the bar, rounded as the web client rounds it, at least one step.
    let page = (maximum.saturating_add(5) / 10).max(1);
    match key {
        "right" | "up" => Some((value + 1).min(maximum)),
        "left" | "down" => Some(value.saturating_sub(1)),
        "pageup" => Some(value.saturating_add(page).min(maximum)),
        "pagedown" => Some(value.saturating_sub(page)),
        "home" => Some(0),
        "end" => Some(maximum),
        _ => None,
    }
}

/// A press on the knob: where the pointer went down and where the knob's centre stood then.
#[derive(Debug, Clone, Copy)]
struct KnobPress {
    start_x: Pixels,
    start_centre: Pixels,
    /// Past the start distance once: from then on the knob follows every move.
    has_moved: bool,
}

impl KnobPress {
    /// Where the knob's centre goes with the pointer at `x`: as far as the pointer moved,
    /// wherever on the knob it was grabbed. `None` until the press moved `start_distance`, so a
    /// click on the knob changes nothing.
    fn centre_after_move(&mut self, x: Pixels, start_distance: Pixels) -> Option<Pixels> {
        self.has_moved |= (x - self.start_x).abs() >= start_distance;
        self.has_moved
            .then(|| self.start_centre + (x - self.start_x))
    }
}

/// Where a dragged bar stands: the press, the value under the pointer or the keys while it moves,
/// then the one sent with the bar's value it replaces, until the instance answers.
#[derive(Debug, Clone, Copy, Default)]
struct KnobDrag {
    is_dragging: bool,
    press: Option<KnobPress>,
    draft: Option<u32>,
    sent: Option<(u32, u32)>,
    /// Counts the values sent, so only a refusal of the latest puts the bar back.
    sends: u64,
}

impl KnobDrag {
    /// The value the card shows for a bar standing at `value`.
    fn shown(self, value: u32) -> u32 {
        self.draft
            .or(self
                .sent
                .filter(|(_, original)| *original == value)
                .map(|(sent, _)| sent))
            .unwrap_or(value)
    }

    /// Sends `value` in place of the bar's `original`; the number to revert it by.
    fn send(&mut self, value: u32, original: u32) -> u64 {
        self.sends += 1;
        self.sent = Some((value, original));
        self.sends
    }

    /// The instance refused send `send`: the bar goes back, unless a later value was sent since.
    fn revert(&mut self, send: u64) {
        if send == self.sends {
            self.sent = None;
        }
    }
}

/// Runs with the value let go on and what puts the bar back if the instance refuses it.
pub type ProgressValueHandler =
    Arc<dyn Fn(u32, Rc<dyn Fn(&mut App)>, &mut Window, &mut App) + 'static>;

/// The knob as a slider (owner, 2026-12-08), for whoever may update the bar: dragged past the drag
/// start distance, it follows the pointer by whole steps (a click changes nothing); the arrows,
/// Page Up, Page Down, Home and End move it while it has the focus; one change is sent when it is
/// let go.
struct KnobSlider {
    id: ElementId,
    label: SharedString,
    spoken: SharedString,
    value: u32,
    bar_value: u32,
    maximum: u32,
    is_dragging: bool,
    drag: Entity<KnobDrag>,
    on_set_value: ProgressValueHandler,
}

impl KnobSlider {
    #[allow(clippy::too_many_lines)] // One slider's handlers, in the order they happen.
    fn attach(self, knob: gpui::Div, window: &mut Window, cx: &mut App) -> AnyElement {
        let focus = remembered_focus_handle(&self.id, window, cx);
        let track_bounds = window.use_keyed_state(child_id(&self.id, "track"), cx, |_, _| {
            Bounds::<Pixels>::default()
        });
        let maximum = self.maximum;
        let bar_value = self.bar_value;
        let value = self.value;
        let on_set_value = self.on_set_value;
        let rem = window.rem_size();
        // The knob at rest: its drag scale does not move where its centre travels.
        let knob_size = length(COMPONENT_PROGRESS_BAR_KNOB_SIZE).to_pixels(rem);
        let start_distance = length(COMPONENT_CHANNEL_DRAG_START_DISTANCE).to_pixels(rem);
        // Lets go: one request when the value moved, the bar put back if it is refused.
        let let_go = {
            let drag = self.drag.clone();
            let on_set_value = on_set_value.clone();
            move |window: &mut Window, cx: &mut App| {
                let draft = drag.read(cx).draft.filter(|draft| *draft != bar_value);
                let send = drag.update(cx, |drag, cx| {
                    drag.is_dragging = false;
                    drag.press = None;
                    drag.draft = None;
                    cx.notify();
                    draft.map(|draft| drag.send(draft, bar_value))
                });
                if let (Some(draft), Some(send)) = (draft, send) {
                    let reverted = drag.clone();
                    let revert: Rc<dyn Fn(&mut App)> = Rc::new(move |cx: &mut App| {
                        reverted.update(cx, |drag, cx| {
                            drag.revert(send);
                            cx.notify();
                        });
                    });
                    on_set_value(draft, revert, window, cx);
                }
            }
        };
        let let_go = Rc::new(let_go);
        let (down_drag, down_track) = (self.drag.clone(), track_bounds.clone());
        let (paint_drag, paint_track) = (self.drag.clone(), track_bounds);
        let (key_drag, key_up_drag) = (self.drag.clone(), self.drag.clone());
        let (paint_let_go, key_let_go) = (let_go.clone(), let_go);
        let is_ring_shown = is_focus_visible(&focus, window);
        div()
            .size_full()
            .child(
                // Measures the track for the pointer and, while dragging, follows the pointer
                // across the whole window, as the sound's waveform does.
                canvas(
                    move |bounds, _, cx| paint_track.update(cx, |stored, _| *stored = bounds),
                    move |track, (), window, cx| {
                        if !paint_drag.read(cx).is_dragging {
                            return;
                        }
                        let (move_drag, up_drag) = (paint_drag.clone(), paint_drag);
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                            if !phase.bubble() || !move_drag.read(cx).is_dragging {
                                return;
                            }
                            move_drag.update(cx, |drag, cx| {
                                let centre = drag.press.as_mut().and_then(|press| {
                                    press.centre_after_move(event.position.x, start_distance)
                                });
                                if let Some(centre) = centre {
                                    drag.draft = Some(value_at_knob_centre(
                                        centre, track, knob_size, maximum,
                                    ));
                                    cx.notify();
                                }
                            });
                        });
                        let let_go = paint_let_go;
                        window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                            if phase.bubble() && up_drag.read(cx).is_dragging {
                                let_go(window, cx);
                            }
                        });
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(
                knob.id(self.id)
                    .role(Role::Slider)
                    .aria_label(self.label)
                    .aria_value(self.spoken)
                    .aria_numeric_value(f64::from(value))
                    .aria_min_numeric_value(0.0)
                    .aria_max_numeric_value(f64::from(maximum))
                    .track_focus(&focus)
                    .cursor_grab()
                    .when(self.is_dragging, gpui::Styled::cursor_grabbing)
                    .on_mouse_down(
                        MouseButton::Left,
                        move |event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            let start_centre = knob_centre_of_value(
                                value,
                                *down_track.read(cx),
                                knob_size,
                                maximum,
                            );
                            down_drag.update(cx, |drag, cx| {
                                drag.is_dragging = true;
                                drag.press = Some(KnobPress {
                                    start_x: event.position.x,
                                    start_centre,
                                    has_moved: false,
                                });
                                cx.notify();
                            });
                            // The next paint registers the window-level drag listeners.
                            window.refresh();
                        },
                    )
                    .on_key_down(move |event: &KeyDownEvent, _, cx| {
                        if event.keystroke.modifiers.modified() {
                            return;
                        }
                        if let Some(next) = value_after_key(&event.keystroke.key, value, maximum) {
                            cx.stop_propagation();
                            key_drag.update(cx, |drag, cx| {
                                drag.draft = Some(next);
                                cx.notify();
                            });
                        }
                    })
                    // One change per run of keys: sent when the key is let go.
                    .on_key_up(move |event: &KeyUpEvent, window, cx| {
                        if value_after_key(&event.keystroke.key, value, maximum).is_some()
                            && key_up_drag.read(cx).draft.is_some()
                        {
                            key_let_go(window, cx);
                        }
                    })
                    .when(is_ring_shown, |knob| {
                        knob.child(focus_ring(RADIUS_FULL, cx))
                    }),
            )
            .into_any_element()
    }
}

// ---- Progress bar --------------------------------------------------------------------------

/// A progress bar in a message: its label and level; its author and moderators update it.
#[derive(IntoElement)]
pub struct ProgressBarCard {
    id: ElementId,
    bar: ProgressBar,
    is_pending: bool,
    on_update: Option<ActivationHandler>,
    on_set_value: Option<ProgressValueHandler>,
}

impl ProgressBarCard {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, bar: ProgressBar) -> Self {
        Self {
            id: id.into(),
            bar,
            is_pending: false,
            on_update: None,
            on_set_value: None,
        }
    }

    #[must_use]
    pub fn pending(mut self, is_pending: bool) -> Self {
        self.is_pending = is_pending;
        self
    }

    /// "Update", for its author and moderators.
    #[must_use]
    pub fn on_update(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_update = Some(Arc::new(handler));
        self
    }

    /// The knob let go on a value, for the same readers as "Update": `revert` puts the bar back
    /// if the instance refuses it.
    #[must_use]
    pub fn on_set_value(
        mut self,
        handler: impl Fn(u32, Rc<dyn Fn(&mut App)>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_set_value = Some(Arc::new(handler));
        self
    }
}

impl RenderOnce for ProgressBarCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let words = strings(cx).progress_bars();
        let id = self.id;
        let bar = self.bar;
        let drag = window.use_keyed_state(child_id(&id, "drag"), cx, |_, _| KnobDrag::default());
        let state = *drag.read(cx);
        // The instance answered (or the bar moved meanwhile): the sent value is no longer shown.
        if state
            .sent
            .is_some_and(|(_, original)| original != bar.value)
        {
            drag.update(cx, |drag, _| drag.sent = None);
        }
        let shown_value = state.shown(bar.value);
        let percent = i64::from(progress_percent(shown_value, bar.maximum));
        let (value, maximum) = (i64::from(shown_value), i64::from(bar.maximum));
        let label: SharedString = bar.label.clone().into();
        let spoken = words.spoken(value, maximum, percent);
        let slider = self
            .on_set_value
            .filter(|_| !self.is_pending)
            .map(|on_set_value| KnobSlider {
                id: child_id(&id, "knob"),
                label: label.clone(),
                spoken: spoken.clone().into(),
                value: shown_value,
                bar_value: bar.value,
                maximum: bar.maximum,
                is_dragging: state.is_dragging,
                drag: drag.clone(),
                on_set_value,
            });
        let is_slider = slider.is_some();
        let hover = remembered_hover(&id, window, cx);
        let motion = if cx.reduce_motion() {
            BarMotion::default()
        } else {
            let is_held = *hover.read(cx) || state.is_dragging;
            // The executor's clock, which tests drive.
            let now = cx.background_executor().now();
            window
                .use_keyed_state(child_id(&id, "motion"), cx, |_, _| {
                    ProgressMotion::new(shown_value)
                })
                .update(cx, |motion, _| motion.advance(shown_value, is_held, now))
        };
        let update_button = self
            .on_update
            .filter(|_| !self.is_pending)
            .map(|on_update| {
                pill_button(
                    child_id(&id, "update"),
                    Some(IconName::PencilSimple),
                    words.update().into(),
                    on_update,
                )
            });
        #[allow(clippy::cast_precision_loss)] // A percentage, at most 100.
        let track = progress_track(
            &child_id(&id, "track"),
            percent as f32,
            slider,
            motion,
            window,
            cx,
        );
        let level = level(
            &child_id(&id, "level"),
            label.clone(),
            shown_value,
            bar.maximum,
            spoken,
            track,
            is_slider,
            window,
            cx,
        );
        card_frame(
            id.clone(),
            label.clone(),
            COMPONENT_CHECKLIST_MAX_WIDTH,
            window,
            cx,
        )
        .on_hover(move |is_hovered, _, cx| {
            hover.update(cx, |remembered, cx| {
                *remembered = *is_hovered;
                cx.notify();
            });
        })
        .child(card_heading(
            IconName::Gauge,
            label,
            Some(accent_chip(words.figure(value, maximum, percent), window, cx).into_any_element()),
            cx,
        ))
        .child(level)
        .children(update_button.map(|button| div().flex().justify_end().child(button)))
    }
}

impl std::fmt::Debug for ProgressBarCard {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProgressBarCard")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

// ---- Role menu -----------------------------------------------------------------------------

/// Runs with a role's id and whether the reader takes it (`true`) or gives it back.
pub type RoleOptionHandler = Arc<dyn Fn(Snowflake, bool, &mut Window, &mut App) + 'static>;

/// One role a menu offers, as the reader sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleMenuPill {
    pub role_id: Snowflake,
    pub label: String,
    /// The role's colour (`0xRRGGBB`), 0 when it has none.
    pub colour: u32,
    pub emoji: Option<ReactionAppearance>,
    /// The reader holds it, or asked for it and the answer is on its way.
    pub is_taken: bool,
}

/// A role menu in a message (ADR-0069): its title and mode, its description, then one pill per
/// role, apricot on its lip once the reader holds it ("you", ADR-0022), a hollow with a plus
/// otherwise. The footer says how the menu works and gives role managers "Edit" and "Close".
#[derive(IntoElement)]
pub struct RoleMenuCard {
    id: ElementId,
    menu: RoleMenu,
    pills: Vec<RoleMenuPill>,
    is_pending: bool,
    /// Whoever reads the channel, while none of their clicks on this menu is on its way.
    can_take: bool,
    on_toggle: Option<RoleOptionHandler>,
    on_edit: Option<ActivationHandler>,
    /// "Close", or "Reopen" once closed.
    on_toggle_closed: Option<ActivationHandler>,
}

impl RoleMenuCard {
    /// `pills` are the options whose role the reader still knows, in the menu's order.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, menu: RoleMenu, pills: Vec<RoleMenuPill>) -> Self {
        Self {
            id: id.into(),
            menu,
            pills,
            is_pending: false,
            can_take: false,
            on_toggle: None,
            on_edit: None,
            on_toggle_closed: None,
        }
    }

    #[must_use]
    pub fn pending(mut self, is_pending: bool) -> Self {
        self.is_pending = is_pending;
        self
    }

    #[must_use]
    pub fn can_take(mut self, can_take: bool) -> Self {
        self.can_take = can_take;
        self
    }

    #[must_use]
    pub fn on_toggle(
        mut self,
        handler: impl Fn(Snowflake, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Arc::new(handler));
        self
    }

    /// "Edit" and "Close" (or "Reopen" once closed), for role managers.
    #[must_use]
    pub fn on_manage(
        mut self,
        on_edit: impl Fn(&mut Window, &mut App) + 'static,
        on_toggle_closed: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_edit = Some(Arc::new(on_edit));
        self.on_toggle_closed = Some(Arc::new(on_toggle_closed));
        self
    }
}

/// The round at a pill's start: the role's colour with a plus, or the apricot pill's dark round
/// with a check once taken.
fn role_mark(colour: u32, is_taken: bool, cx: &App) -> gpui::Div {
    let tokens = theme(cx);
    let (background, glyph, ink) = if is_taken {
        (
            color(tokens.component_role_menu_mark_taken_background),
            IconName::Check,
            color(tokens.component_role_menu_mark_taken_glyph),
        )
    } else {
        let background = if colour == NO_ROLE_COLOR {
            color(tokens.component_role_menu_mark_background)
        } else {
            // A role's colour is the admin's data, not a token: opaque `0xRRGGBB`.
            color((colour << 8) | 0xFF)
        };
        (
            background,
            IconName::Plus,
            color(tokens.component_role_menu_mark_glyph),
        )
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(length(COMPONENT_ROLE_MENU_MARK_SIZE))
        .rounded_full()
        .bg(background)
        .child(icon(glyph, COMPONENT_ROLE_MENU_MARK_GLYPH_SIZE, ink))
}

impl RenderOnce for RoleMenuCard {
    #[allow(clippy::too_many_lines)] // One card, in the order it is drawn, as the web's markup.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme(cx);
        let words = strings(cx).role_menus();
        let id = self.id;
        let menu = &self.menu;
        let title: SharedString = menu.title.clone().into();
        let is_single = menu.mode == RoleMenuMode::Single;
        let can_take_now = self.can_take && !self.is_pending;

        let pills: Vec<AnyElement> = self
            .pills
            .into_iter()
            .map(|pill| {
                let role_id = pill.role_id;
                let is_taken = pill.is_taken;
                let pill_id = ElementId::NamedChild(
                    Arc::new(id.clone()),
                    SharedString::from(format!("role-{role_id}")),
                );
                let can_press = can_press_role_option(menu, is_taken);
                let is_pressable = can_take_now && can_press;
                let is_kept_for_good = menu.mode == RoleMenuMode::Verification && is_taken;
                let focus_handle = remembered_focus_handle(&pill_id, window, cx);
                let hover = remembered_hover(&pill_id, window, cx);
                let is_hovered = is_pressable && *hover.read(cx);
                let background = color(match (is_taken, is_hovered) {
                    (true, true) => tokens.component_role_menu_option_taken_background_hover,
                    (true, false) => tokens.component_role_menu_option_taken_background,
                    (false, true) => tokens.component_role_menu_option_background_hover,
                    (false, false) => tokens.component_role_menu_option_background,
                });
                let on_toggle = self.on_toggle.clone().filter(|_| is_pressable);
                let emoji = pill.emoji.as_ref().map(|appearance| {
                    reaction_emoji(appearance, COMPONENT_ROLE_MENU_EMOJI_SIZE, window, cx)
                });
                let kept_label: SharedString = words.taken_for_good().into();
                let row = div()
                    .id(pill_id.clone())
                    .debug_selector(move || format!("role-menu-option-{role_id}"))
                    .role(if is_single {
                        Role::RadioButton
                    } else {
                        Role::CheckBox
                    })
                    .aria_label(pill.label.clone())
                    .aria_toggled(if is_taken {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .when(is_kept_for_good, |row| {
                        row.aria_description(kept_label.clone())
                    })
                    .track_focus(&focus_handle)
                    .relative()
                    .flex()
                    .items_center()
                    .max_w_full()
                    .gap(length(COMPONENT_ROLE_MENU_OPTION_INNER_GAP))
                    .min_h(length(COMPONENT_ROLE_MENU_OPTION_MIN_HEIGHT))
                    .pl(length(COMPONENT_ROLE_MENU_OPTION_PADDING_INLINE_START))
                    .pr(length(COMPONENT_ROLE_MENU_OPTION_PADDING_INLINE_END))
                    .py(length(COMPONENT_ROLE_MENU_OPTION_PADDING_BLOCK))
                    .rounded(length(COMPONENT_ROLE_MENU_OPTION_RADIUS))
                    .bg(colour_transition(
                        child_id(&pill_id, "background"),
                        background,
                        window,
                        cx,
                    ))
                    .map(|row| {
                        if is_taken {
                            row.shadow(lip_shadow(
                                color(tokens.component_role_menu_option_taken_lip),
                                COMPONENT_ROLE_MENU_OPTION_LIP_HEIGHT,
                                window.rem_size(),
                            ))
                        } else {
                            // Its top edge in shade, so the hollow reads sunken in the card.
                            row.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded(length(COMPONENT_ROLE_MENU_OPTION_RADIUS))
                                    .border_t(length(COMPONENT_MESSAGE_CARD_WELL_INSET_HEIGHT))
                                    .border_color(color(tokens.component_message_card_well_inset)),
                            )
                        }
                    })
                    .when(!can_press, |row| {
                        row.opacity(COMPONENT_ROLE_MENU_OPTION_DISABLED_OPACITY)
                    })
                    .when(is_pressable, gpui::Styled::cursor_pointer)
                    .when(is_kept_for_good, |row| {
                        row.tooltip(move |_, cx| Tooltip::view(kept_label.clone(), cx))
                            .tooltip_show_delay(Tooltip::show_delay())
                    })
                    .on_hover(move |is_hovered, _, cx| {
                        hover.update(cx, |remembered, cx| {
                            *remembered = *is_hovered;
                            cx.notify();
                        });
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(on_toggle) = &on_toggle {
                            on_toggle(role_id, !is_taken, window, cx);
                        }
                    })
                    .child(role_mark(pill.colour, is_taken, cx))
                    .children(emoji)
                    .child(
                        with_type(div(), TYPE_MESSAGE)
                            .min_w_0()
                            .font_weight(FontWeight::BOLD)
                            .text_color(color(if is_taken {
                                tokens.component_role_menu_option_taken_text
                            } else {
                                tokens.component_role_menu_option_text
                            }))
                            .child(pill.label),
                    )
                    .when(is_focus_visible(&focus_handle, window), |row| {
                        row.child(inset_focus_ring(COMPONENT_ROLE_MENU_OPTION_RADIUS, cx))
                    });
                inert_for_screen_readers(row, !is_pressable).into_any_element()
            })
            .collect();

        let mode_chip = chip(cx).map(|chip| {
            if menu.is_closed {
                chip.debug_selector(|| "role-menu-closed".to_owned())
                    .child(icon(
                        IconName::Lock,
                        COMPONENT_MESSAGE_CARD_CHIP_ICON_SIZE,
                        color(tokens.component_message_card_chip_text),
                    ))
                    .child(words.closed())
            } else {
                chip.child(match menu.mode {
                    RoleMenuMode::Multiple => words.modes().multiple(),
                    RoleMenuMode::Single => words.modes().single(),
                    RoleMenuMode::Verification => words.modes().verification(),
                    RoleMenuMode::Unknown => words.modes().unknown(),
                })
            }
        });
        let hint = if menu.is_closed {
            words.closed_hint()
        } else {
            match menu.mode {
                RoleMenuMode::Multiple => words.hints().multiple(),
                RoleMenuMode::Single => words.hints().single(),
                RoleMenuMode::Verification => words.hints().verification(),
                RoleMenuMode::Unknown => words.hints().unknown(),
            }
        };
        let is_closed = menu.is_closed;
        let manage_buttons: Vec<AnyElement> = match (self.on_edit, self.on_toggle_closed) {
            // A newer server's mode is shown, never saved back from here.
            (Some(on_edit), Some(on_toggle_closed))
                if !self.is_pending && can_manage_role_menu_here(menu) =>
            {
                let (glyph, label) = if is_closed {
                    (None, words.reopen())
                } else {
                    (Some(IconName::Lock), words.close())
                };
                vec![
                    pill_button(
                        child_id(&id, "edit"),
                        Some(IconName::PencilSimple),
                        words.edit().into(),
                        on_edit,
                    ),
                    div()
                        .debug_selector(|| "role-menu-close".to_owned())
                        .child(pill_button(
                            child_id(&id, "close"),
                            glyph,
                            label.into(),
                            on_toggle_closed,
                        ))
                        .into_any_element(),
                ]
            }
            _ => Vec::new(),
        };
        let has_pills = !pills.is_empty();

        card_frame(
            id.clone(),
            title.clone(),
            COMPONENT_ROLE_MENU_MAX_WIDTH,
            window,
            cx,
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(length(COMPONENT_POLL_HEADER_GAP))
                .child(card_heading(
                    IconName::Users,
                    title.clone(),
                    Some(mode_chip.into_any_element()),
                    cx,
                ))
                .when(!menu.description.is_empty(), |header| {
                    header.child(
                        with_type(div(), TYPE_BODY)
                            .pl(length(
                                COMPONENT_MESSAGE_CARD_DISC_SIZE + COMPONENT_CHECKLIST_HEADER_GAP,
                            ))
                            .text_color(color(tokens.component_role_menu_description_text))
                            .child(menu.description.clone()),
                    )
                }),
        )
        .map(|card| {
            if has_pills {
                card.child(
                    div()
                        .id(child_id(&id, "options"))
                        .role(if is_single {
                            Role::RadioGroup
                        } else {
                            Role::Group
                        })
                        .aria_label(title)
                        .flex()
                        .flex_wrap()
                        .gap(length(COMPONENT_ROLE_MENU_OPTIONS_GAP))
                        .children(pills),
                )
            } else {
                card.child(
                    with_type(div(), TYPE_BODY)
                        .debug_selector(|| "role-menu-empty".to_owned())
                        .text_color(color(tokens.component_role_menu_hint_text))
                        .child(words.no_role_left()),
                )
            }
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(length(SPACE_XS))
                .child(
                    with_type(div(), TYPE_BODY_SM)
                        .text_color(color(tokens.component_role_menu_hint_text))
                        .child(hint),
                )
                .child(div().flex_1())
                .children(manage_buttons),
        )
    }
}

impl std::fmt::Debug for RoleMenuCard {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RoleMenuCard")
            .field("id", &self.id)
            .field("pills", &self.pills)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod knob_tests {
    use gpui::{point, px, size};

    use super::*;

    #[test]
    fn a_dragged_knob_lands_on_whole_steps_between_0_and_the_maximum() {
        // A 20 px knob on a 220 px track: its centre travels 200 px, from 110 to 310.
        let track = Bounds::new(point(px(100.0), px(0.0)), size(px(220.0), px(20.0)));
        let knob = px(20.0);
        assert_eq!(value_at_knob_centre(px(170.0), track, knob, 10), 3);
        assert_eq!(value_at_knob_centre(px(50.0), track, knob, 10), 0);
        assert_eq!(value_at_knob_centre(px(400.0), track, knob, 10), 10);
        for value in [0, 3, 10] {
            let centre = knob_centre_of_value(value, track, knob, 10);
            assert_eq!(value_at_knob_centre(centre, track, knob, 10), value);
        }
        let empty = Bounds::new(point(px(0.0), px(0.0)), size(px(10.0), px(20.0)));
        assert_eq!(value_at_knob_centre(px(10.0), empty, knob, 10), 0);
    }

    #[test]
    fn a_press_moves_the_knob_only_past_the_start_distance_then_by_the_pointers_moves() {
        let mut press = KnobPress {
            start_x: px(118.0),
            start_centre: px(110.0),
            has_moved: false,
        };
        assert_eq!(press.centre_after_move(px(118.0), px(4.0)), None);
        assert_eq!(press.centre_after_move(px(121.0), px(4.0)), None);
        assert_eq!(press.centre_after_move(px(138.0), px(4.0)), Some(px(130.0)));
        assert_eq!(
            press.centre_after_move(px(119.0), px(4.0)),
            Some(px(111.0)),
            "once moved, it follows back too"
        );
    }

    #[test]
    fn the_keys_move_one_step_a_tenth_or_to_the_ends() {
        assert_eq!(value_after_key("right", 4, 10), Some(5));
        assert_eq!(value_after_key("left", 4, 10), Some(3));
        assert_eq!(value_after_key("right", 10, 10), Some(10));
        assert_eq!(value_after_key("down", 0, 10), Some(0));
        assert_eq!(value_after_key("pageup", 40, 100), Some(50));
        assert_eq!(value_after_key("pagedown", 5, 100), Some(0));
        assert_eq!(value_after_key("pageup", 2, 5), Some(3));
        assert_eq!(value_after_key("pageup", 0, 15), Some(2));
        assert_eq!(value_after_key("home", 4, 10), Some(0));
        assert_eq!(value_after_key("end", 4, 10), Some(10));
        assert_eq!(value_after_key("a", 4, 10), None);
    }

    #[test]
    fn a_sent_value_shows_until_the_bar_moves() {
        let sent = KnobDrag {
            sent: Some((40, 75)),
            ..KnobDrag::default()
        };
        assert_eq!(sent.shown(75), 40, "waiting for the answer");
        assert_eq!(sent.shown(40), 40, "taken");
        assert_eq!(sent.shown(60), 60, "the bar moved meanwhile");
        let dragging = KnobDrag {
            is_dragging: true,
            draft: Some(12),
            ..KnobDrag::default()
        };
        assert_eq!(dragging.shown(75), 12);
    }

    #[test]
    fn refusing_an_earlier_value_keeps_the_latest_one_sent() {
        let mut drag = KnobDrag::default();
        let first = drag.send(40, 75);
        let second = drag.send(60, 75);
        drag.revert(first);
        assert_eq!(drag.shown(75), 60);
        drag.revert(second);
        assert_eq!(drag.shown(75), 75);
    }

    #[test]
    fn the_stripes_move_while_held_and_a_while_after_a_change_and_stop_where_they_stand() {
        let start = Instant::now();
        let at = |milliseconds: u64| start + Duration::from_millis(milliseconds);
        let mut motion = ProgressMotion::new(40);
        assert_eq!(motion.advance(40, false, at(0)), BarMotion::default());
        assert_eq!(motion.advance(40, false, at(5_000)), BarMotion::default());
        // Pointed at for a second.
        assert!(motion.advance(40, true, at(6_000)).is_moving);
        let left = motion.advance(40, false, at(7_000));
        assert_eq!(
            left,
            BarMotion {
                is_moving: false,
                clock: Duration::from_secs(1)
            }
        );
        assert_eq!(motion.advance(40, false, at(9_000)), left, "still at rest");
        // A new value moves them on from there, until the delay after it ends.
        let changed = motion.advance(50, false, at(10_000));
        assert_eq!(
            changed,
            BarMotion {
                is_moving: true,
                clock: Duration::from_secs(1)
            }
        );
        assert!(motion.advance(50, false, at(13_900)).is_moving);
        assert_eq!(
            motion.advance(50, false, at(14_000)),
            BarMotion {
                is_moving: false,
                clock: Duration::from_secs(5)
            }
        );
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext, VisualTestContext, WindowAppearance};
    use mellow_protocol::{ChecklistItem, ChecklistTick, Snowflake};

    use super::*;
    use crate::theme::ActiveTheme;

    /// One checklist card, drawn as the conversation draws it.
    struct ChecklistHarness {
        checklist: Checklist,
        is_pending: bool,
        can_tick: bool,
        can_write: bool,
    }

    impl Render for ChecklistHarness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let ticked_by = if self.is_pending {
                // The outbox has no labels: a pending card gets none, as `card_for_pending`.
                Vec::new()
            } else {
                self.checklist
                    .items
                    .iter()
                    .map(|item| {
                        item.checked.map(|_| ChecklistTickLabels {
                            name: "Ada".into(),
                            when: "Today at 14:32".into(),
                            sentence: "Ticked by Ada, Sunday at 14:32".into(),
                        })
                    })
                    .collect()
            };
            div().size_full().child(
                ChecklistCard::new("checklist", self.checklist.clone(), ticked_by)
                    .pending(self.is_pending)
                    .can_tick(self.can_tick)
                    .can_write(self.can_write),
            )
        }
    }

    fn release(ticked: &[u32]) -> Checklist {
        let item = |id: u32, text: &str| ChecklistItem {
            id,
            text: text.into(),
            checked: ticked.contains(&id).then_some(ChecklistTick {
                user_id: Snowflake::from_raw(7),
                at_unix_milliseconds: 1_000,
            }),
        };
        Checklist {
            title: "Release".into(),
            items: vec![item(1, "Tag"), item(2, "Build"), item(3, "Deploy")],
            revision: 1,
        }
    }

    fn draw(harness: ChecklistHarness, cx: &mut TestAppContext) -> &mut VisualTestContext {
        cx.update(|cx| cx.set_global(ActiveTheme::for_appearance(WindowAppearance::Dark)));
        let (_, cx) = cx.add_window_view(|_, _| harness);
        cx.run_until_parked();
        cx
    }

    fn ticking(checklist: Checklist) -> ChecklistHarness {
        ChecklistHarness {
            checklist,
            is_pending: false,
            can_tick: true,
            can_write: true,
        }
    }

    #[gpui::test]
    fn the_level_counts_ticked_items_in_its_chip(cx: &mut TestAppContext) {
        let cx = draw(ticking(release(&[1])), cx);
        assert!(cx.debug_bounds("checklist-count").is_some());
        assert!(cx.debug_bounds("checklist-complete").is_none());
    }

    #[gpui::test]
    fn a_finished_list_says_so_instead_of_its_figure(cx: &mut TestAppContext) {
        let cx = draw(ticking(release(&[1, 2, 3])), cx);
        assert!(cx.debug_bounds("checklist-complete").is_some());
        assert!(cx.debug_bounds("checklist-count").is_none());
    }

    #[gpui::test]
    fn inert_boxes_say_why_in_words(cx: &mut TestAppContext) {
        let cx = draw(
            ChecklistHarness {
                can_tick: false,
                can_write: false,
                ..ticking(release(&[]))
            },
            cx,
        );
        assert!(cx.debug_bounds("checklist-read-only").is_some());
        assert!(cx.debug_bounds("checklist-cannot-tick").is_none());
    }

    #[gpui::test]
    fn a_reader_who_writes_but_may_not_tick_is_not_told_the_place_is_read_only(
        cx: &mut TestAppContext,
    ) {
        let cx = draw(
            ChecklistHarness {
                can_tick: false,
                ..ticking(release(&[]))
            },
            cx,
        );
        assert!(cx.debug_bounds("checklist-cannot-tick").is_some());
        assert!(cx.debug_bounds("checklist-read-only").is_none());
    }

    #[gpui::test]
    fn a_reader_who_ticks_sees_no_hint(cx: &mut TestAppContext) {
        let cx = draw(ticking(release(&[])), cx);
        assert!(cx.debug_bounds("checklist-read-only").is_none());
        assert!(cx.debug_bounds("checklist-cannot-tick").is_none());
    }

    #[gpui::test]
    fn a_pending_card_shows_every_item_without_labels_or_hint(cx: &mut TestAppContext) {
        let cx = draw(
            ChecklistHarness {
                is_pending: true,
                ..ticking(release(&[]))
            },
            cx,
        );
        for row in ["checklist-row-1", "checklist-row-2", "checklist-row-3"] {
            assert!(
                cx.debug_bounds(row).is_some(),
                "{row} must be drawn while the card is sending"
            );
        }
        assert!(cx.debug_bounds("checklist-read-only").is_none());
        assert!(cx.debug_bounds("checklist-cannot-tick").is_none());
    }
}

#[cfg(test)]
mod progress_tests {
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    use gpui::{
        Context, Modifiers, Render, TestAppContext, VisualTestContext, WindowAppearance, point,
    };

    use super::*;
    use crate::theme::ActiveTheme;

    /// One progress bar card its reader may drag, counting the conversation's renders and the
    /// values it sends.
    struct ProgressHarness {
        bar: ProgressBar,
        renders: Rc<Cell<usize>>,
        sent: Rc<RefCell<Vec<u32>>>,
    }

    impl Render for ProgressHarness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.renders.set(self.renders.get() + 1);
            let sent = self.sent.clone();
            div().size_full().child(
                ProgressBarCard::new("bar", self.bar.clone())
                    .on_set_value(move |value, _, _, _| sent.borrow_mut().push(value)),
            )
        }
    }

    struct Drawn<'a> {
        cx: &'a mut VisualTestContext,
        view: Entity<ProgressHarness>,
        renders: Rc<Cell<usize>>,
        sent: Rc<RefCell<Vec<u32>>>,
    }

    fn draw(value: u32, cx: &mut TestAppContext) -> Drawn<'_> {
        cx.update(|cx| cx.set_global(ActiveTheme::for_appearance(WindowAppearance::Dark)));
        let renders = Rc::new(Cell::new(0));
        let sent = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view({
            let (renders, sent) = (renders.clone(), sent.clone());
            move |_, _| ProgressHarness {
                bar: ProgressBar {
                    label: "Release".into(),
                    value,
                    maximum: 100,
                    revision: 1,
                },
                renders,
                sent,
            }
        });
        cx.run_until_parked();
        Drawn {
            cx,
            view,
            renders,
            sent,
        }
    }

    impl Drawn<'_> {
        /// The conversation's renders while `duration` passes on the test clock, in steps.
        fn renders_during(&mut self, duration: Duration) -> usize {
            let before = self.renders.get();
            let step = Duration::from_millis(10);
            let mut elapsed = Duration::ZERO;
            while elapsed < duration {
                self.cx.executor().advance_clock(step);
                self.cx.run_until_parked();
                elapsed += step;
            }
            self.renders.get() - before
        }

        /// Where the knob's centre stands for `value` of 100, as the track places it.
        fn knob_centre(&mut self, value: u32) -> gpui::Point<Pixels> {
            let track = self.cx.debug_bounds("progress-track").unwrap();
            let knob = self.cx.update(|window, _| {
                length(COMPONENT_PROGRESS_BAR_KNOB_SIZE).to_pixels(window.rem_size())
            });
            #[allow(clippy::cast_precision_loss)] // At most 100.
            let share = value as f32 / 100.0;
            point(
                track.origin.x + knob / 2.0 + (track.size.width - knob) * share,
                track.center().y,
            )
        }

        fn press(&mut self, at: gpui::Point<Pixels>) {
            self.cx
                .simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
            self.cx.run_until_parked();
        }

        fn drag_to(&mut self, at: gpui::Point<Pixels>) {
            self.cx
                .simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
            self.cx.run_until_parked();
        }

        fn let_go(&mut self, at: gpui::Point<Pixels>) {
            self.cx
                .simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
            self.cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn a_click_on_the_knob_sends_nothing(cx: &mut TestAppContext) {
        let mut drawn = draw(10, cx);
        let knob = drawn.knob_centre(10);
        drawn.press(knob);
        drawn.let_go(knob);
        assert_eq!(*drawn.sent.borrow(), Vec::<u32>::new());
    }

    #[gpui::test]
    fn a_dragged_knob_sends_the_value_it_was_moved_to(cx: &mut TestAppContext) {
        let mut drawn = draw(10, cx);
        let (from, to) = (drawn.knob_centre(10), drawn.knob_centre(60));
        drawn.press(from);
        drawn.drag_to(to);
        drawn.let_go(to);
        assert_eq!(*drawn.sent.borrow(), [60]);
    }

    #[gpui::test]
    fn a_bar_at_rest_draws_nothing_more(cx: &mut TestAppContext) {
        let mut drawn = draw(40, cx);
        drawn.renders_during(Duration::from_secs(1));
        let renders = drawn.renders_during(Duration::from_secs(2));
        // 120 before the loops were held to motion (2026-12-08): two 30 fps loops.
        assert_eq!(renders, 0, "renders over 2 s at rest");
    }

    #[gpui::test]
    fn a_pointed_at_bar_moves_and_stops_once_left(cx: &mut TestAppContext) {
        let mut drawn = draw(40, cx);
        let knob = drawn.knob_centre(40);
        drawn.cx.simulate_mouse_move(knob, None, Modifiers::none());
        drawn.cx.run_until_parked();
        let pointed_at = drawn.renders_during(Duration::from_secs(1));
        let away = point(knob.x, knob.y + px(400.0));
        drawn.cx.simulate_mouse_move(away, None, Modifiers::none());
        drawn.cx.run_until_parked();
        drawn.renders_during(Duration::from_millis(100));
        let left = drawn.renders_during(Duration::from_secs(2));
        assert!(
            pointed_at >= 20,
            "renders over 1 s pointed at: {pointed_at}"
        );
        assert_eq!(left, 0, "renders over 2 s once left");
    }

    #[gpui::test]
    fn a_changed_bar_moves_a_few_seconds_then_rests(cx: &mut TestAppContext) {
        let mut drawn = draw(40, cx);
        let view = drawn.view.clone();
        view.update(drawn.cx, |harness, cx| {
            harness.bar.value = 70;
            cx.notify();
        });
        drawn.cx.run_until_parked();
        let after_change = drawn.renders_during(Duration::from_secs(1));
        drawn.renders_during(PROGRESS_BAR_MOTION_AFTER_CHANGE);
        let later = drawn.renders_during(Duration::from_secs(2));
        assert!(
            after_change >= 20,
            "renders over the first second after a change: {after_change}"
        );
        assert_eq!(later, 0, "renders over 2 s once the change has settled");
    }
}

#[cfg(test)]
mod role_menu_tests {
    use std::cell::RefCell;

    use gpui::{Context, Modifiers, Render, TestAppContext, VisualTestContext, WindowAppearance};
    use mellow_protocol::RoleMenuOption;

    use super::*;
    use crate::theme::ActiveTheme;

    const BLUE: Snowflake = Snowflake::from_raw(70);
    const RED: Snowflake = Snowflake::from_raw(71);

    /// One role menu card, as the conversation draws it, recording the clicks it hears.
    struct RoleMenuHarness {
        menu: RoleMenu,
        taken: Vec<Snowflake>,
        is_manager: bool,
        clicks: Rc<RefCell<Vec<(Snowflake, bool)>>>,
        closes: Rc<RefCell<usize>>,
    }

    impl Render for RoleMenuHarness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let pills = self
                .menu
                .options
                .iter()
                .map(|option| RoleMenuPill {
                    role_id: option.role_id,
                    label: option.label.clone(),
                    colour: if option.role_id == BLUE {
                        0x0034_98db
                    } else {
                        0
                    },
                    emoji: option.emoji.clone().map(ReactionAppearance::Unicode),
                    is_taken: self.taken.contains(&option.role_id),
                })
                .collect();
            let clicks = self.clicks.clone();
            let closes = self.closes.clone();
            let card = RoleMenuCard::new("menu", self.menu.clone(), pills)
                .can_take(true)
                .on_toggle(move |role_id, is_taking, _, _| {
                    clicks.borrow_mut().push((role_id, is_taking));
                });
            let card = if self.is_manager {
                card.on_manage(|_, _| {}, move |_, _| *closes.borrow_mut() += 1)
            } else {
                card
            };
            div().size_full().child(card)
        }
    }

    fn colours(mode: RoleMenuMode, is_closed: bool) -> RoleMenu {
        let option = |role_id, label: &str, emoji: Option<&str>| RoleMenuOption {
            role_id,
            label: label.into(),
            emoji: emoji.map(str::to_owned),
        };
        RoleMenu {
            title: "Colours".into(),
            description: "Pick a colour.\nChange it any time.".into(),
            mode,
            options: vec![
                option(BLUE, "Blue", Some("🔵")),
                option(RED, "A very long role label that wraps", None),
            ],
            is_closed,
            revision: 1,
        }
    }

    struct Drawn<'a> {
        cx: &'a mut VisualTestContext,
        clicks: Rc<RefCell<Vec<(Snowflake, bool)>>>,
        closes: Rc<RefCell<usize>>,
    }

    fn draw<'cx>(
        menu: RoleMenu,
        taken: &[Snowflake],
        is_manager: bool,
        cx: &'cx mut TestAppContext,
    ) -> Drawn<'cx> {
        cx.update(|cx| cx.set_global(ActiveTheme::for_appearance(WindowAppearance::Dark)));
        let clicks = Rc::new(RefCell::new(Vec::new()));
        let closes = Rc::new(RefCell::new(0));
        let (_, cx) = cx.add_window_view({
            let (clicks, closes, taken) = (clicks.clone(), closes.clone(), taken.to_vec());
            move |_, _| RoleMenuHarness {
                menu,
                taken,
                is_manager,
                clicks,
                closes,
            }
        });
        cx.run_until_parked();
        Drawn { cx, clicks, closes }
    }

    impl Drawn<'_> {
        fn click(&mut self, selector: &'static str) {
            let bounds = self
                .cx
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} is drawn"));
            self.cx.simulate_click(bounds.center(), Modifiers::none());
            self.cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn a_click_takes_a_free_role_and_gives_back_a_held_one(cx: &mut TestAppContext) {
        let mut drawn = draw(colours(RoleMenuMode::Multiple, false), &[RED], false, cx);
        drawn.click("role-menu-option-70");
        drawn.click("role-menu-option-71");
        assert_eq!(*drawn.clicks.borrow(), [(BLUE, true), (RED, false)]);
        assert!(drawn.cx.debug_bounds("role-menu-closed").is_none());
    }

    #[gpui::test]
    fn a_closed_menu_says_so_and_takes_no_click(cx: &mut TestAppContext) {
        let mut drawn = draw(colours(RoleMenuMode::Multiple, true), &[], false, cx);
        assert!(drawn.cx.debug_bounds("role-menu-closed").is_some());
        drawn.click("role-menu-option-70");
        assert_eq!(*drawn.clicks.borrow(), []);
    }

    #[gpui::test]
    fn a_verification_role_once_taken_stays(cx: &mut TestAppContext) {
        let mut drawn = draw(
            colours(RoleMenuMode::Verification, false),
            &[BLUE],
            false,
            cx,
        );
        drawn.click("role-menu-option-70");
        drawn.click("role-menu-option-71");
        assert_eq!(*drawn.clicks.borrow(), [(RED, true)]);
    }

    #[gpui::test]
    fn managers_close_the_menu_from_its_footer(cx: &mut TestAppContext) {
        {
            let readers = draw(colours(RoleMenuMode::Single, false), &[], false, cx);
            assert!(readers.cx.debug_bounds("role-menu-close").is_none());
        }
        let mut drawn = draw(colours(RoleMenuMode::Single, false), &[], true, cx);
        drawn.click("role-menu-close");
        assert_eq!(*drawn.closes.borrow(), 1);
    }

    #[gpui::test]
    fn a_menu_whose_roles_are_all_gone_says_none_is_left(cx: &mut TestAppContext) {
        let mut menu = colours(RoleMenuMode::Multiple, false);
        menu.options.clear();
        let drawn = draw(menu, &[], false, cx);
        assert!(drawn.cx.debug_bounds("role-menu-empty").is_some());
    }
}
