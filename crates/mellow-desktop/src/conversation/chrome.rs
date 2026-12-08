//! What surrounds the rows (`ChatPane.svelte`, `MessageList.svelte`): the list itself with its
//! keys, the unread bar over its top, the jump bar resting on the composer while older messages
//! show, the typing line, the failure of the last action, the composer, and the layers (pins
//! panel, message menu, emoji picker, confirmation).

use gpui::{
    Animation, AnimationExt as _, AnyElement, Context, ExternalPaths, FontWeight, HighlightStyle,
    InteractiveElement as _, IntoElement, ModifiersChangedEvent, ParentElement as _, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledText, Window, div, list,
    prelude::FluentBuilder as _,
};
use mellow_client_core::DownloadableFile;
use mellow_client_core::shared_logic::format::{
    TypingLine, avatar_tint_number, display_name, typing_line,
};
use mellow_client_core::shared_logic::message_rows::{
    UnreadMarker, arrivals_since_leaving_present, unread_summary,
};
use mellow_protocol::{PublicUser, Snowflake};

use super::ConversationView;
use super::rules::typing_segments;
use crate::components::{
    Avatar, AvatarPerson, Button, ButtonSize, ButtonVariant, LiveRegion as _, icon,
    polite_live_region, with_type,
};
use crate::i18n::strings;
use crate::local_widgets::error_line;
use crate::messages::{local_date_time, message_timestamp_label, picture_for_box};
use crate::pictures::chosen_profile_image_animation;
use crate::session::now_unix_milliseconds;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_COMPOSER_ERROR_PADDING_BLOCK, COMPONENT_COMPOSER_MARGIN_INLINE,
    COMPONENT_COMPOSER_RADIUS, COMPONENT_COMPOSER_TYPING_AVATAR_OVERLAP,
    COMPONENT_COMPOSER_TYPING_AVATAR_RING_WIDTH, COMPONENT_COMPOSER_TYPING_AVATAR_SIZE,
    COMPONENT_COMPOSER_TYPING_DOT_DURATION, COMPONENT_COMPOSER_TYPING_DOT_GAP,
    COMPONENT_COMPOSER_TYPING_DOT_LIFT, COMPONENT_COMPOSER_TYPING_DOT_OPACITY_PEAK,
    COMPONENT_COMPOSER_TYPING_DOT_OPACITY_REST, COMPONENT_COMPOSER_TYPING_DOT_OPACITY_STILL,
    COMPONENT_COMPOSER_TYPING_DOT_SIZE, COMPONENT_COMPOSER_TYPING_DOT_STAGGER,
    COMPONENT_COMPOSER_TYPING_DOTS_PADDING_BLOCK, COMPONENT_COMPOSER_TYPING_DOTS_PADDING_INLINE,
    COMPONENT_COMPOSER_TYPING_GAP, COMPONENT_COMPOSER_TYPING_HEIGHT,
    COMPONENT_COMPOSER_TYPING_MORE_PADDING_INLINE, COMPONENT_DROP_OVERLAY_BORDER_INSET,
    COMPONENT_DROP_OVERLAY_BORDER_WIDTH, COMPONENT_DROP_OVERLAY_GAP,
    COMPONENT_DROP_OVERLAY_ICON_SIZE, COMPONENT_DROP_OVERLAY_MAX_WIDTH,
    COMPONENT_DROP_OVERLAY_PADDING, COMPONENT_DROP_OVERLAY_RADIUS, COMPONENT_JUMP_BAR_HEIGHT,
    COMPONENT_JUMP_BAR_ICON_SIZE, COMPONENT_JUMP_BAR_RADIUS, COMPONENT_NOTICE_BAR_ICON_SIZE,
    SPACE_2XS, SPACE_MD, SPACE_SM, SPACE_XS, TYPE_BODY, TYPE_CATEGORY, TYPE_HEADING_XL,
    TYPE_TYPING,
};
use crate::theme::{color, delay, length, theme};

const LIST_KEY_CONTEXT: &str = "MessageList";
/// The web's `mw-typing-dot`: a dot rises until 30 % of its wave and is back down at 60 %.
const TYPING_DOT_PEAK_SHARE: f32 = 0.3;
const TYPING_DOT_LANDING_SHARE: f32 = 0.6;

/// How high a typing dot is, 0 to 1, at `phase` (0 to 1) of its wave: up and down with the web's
/// `ease-in-out`, then a rest.
fn typing_dot_height(phase: f32) -> f32 {
    let smooth = |share: f32| share * share * (3.0 - 2.0 * share);
    if phase < TYPING_DOT_PEAK_SHARE {
        smooth(phase / TYPING_DOT_PEAK_SHARE)
    } else if phase < TYPING_DOT_LANDING_SHARE {
        1.0 - smooth(
            (phase - TYPING_DOT_PEAK_SHARE) / (TYPING_DOT_LANDING_SHARE - TYPING_DOT_PEAK_SHARE),
        )
    } else {
        0.0
    }
}

/// The typing dots' frame rate (the other endless loops use `LOOPING_ANIMATION_FRAMES_PER_SECOND`).
const TYPING_DOTS_FRAMES_PER_SECOND: f32 = 20.0;

/// Someone typing in the open conversation.
#[derive(Clone)]
pub(super) struct TypingPerson {
    user_id: Snowflake,
    name: String,
    /// `None` while they are not known here yet.
    user: Option<PublicUser>,
}

/// The faces of the named people, each sliding under the one before it, parted by a ring of the
/// conversation's colour, then "+6" for the others.
fn typing_faces(
    named: &[TypingPerson],
    others: usize,
    window: &mut Window,
    cx: &gpui::App,
) -> impl IntoElement {
    let tokens = theme(cx);
    let ring = color(tokens.component_composer_typing_avatar_ring);
    let ringed = |index: usize, face: AnyElement| {
        div()
            .flex_none()
            .rounded_full()
            .bg(ring)
            .p(length(COMPONENT_COMPOSER_TYPING_AVATAR_RING_WIDTH))
            .when(index > 0, |face| {
                face.ml(-length(
                    COMPONENT_COMPOSER_TYPING_AVATAR_OVERLAP
                        + 2.0 * COMPONENT_COMPOSER_TYPING_AVATAR_RING_WIDTH,
                ))
            })
            .child(face)
            .into_any_element()
    };
    let mut faces: Vec<AnyElement> = Vec::with_capacity(named.len() + 1);
    for (index, person) in named.iter().enumerate() {
        let face = match &person.user {
            Some(user) => {
                // Still, as the mention chips' faces.
                let picture = user.avatar.as_ref().map(|avatar| {
                    picture_for_box(
                        DownloadableFile::ProfileImage(avatar.id),
                        COMPONENT_COMPOSER_TYPING_AVATAR_SIZE,
                        COMPONENT_COMPOSER_TYPING_AVATAR_SIZE,
                        chosen_profile_image_animation(avatar, false, cx),
                        window,
                    )
                });
                AvatarPerson::from_user(user, picture)
            }
            None => AvatarPerson {
                initial: person.name.chars().take(1).collect::<String>().into(),
                tint_number: avatar_tint_number(&person.user_id.to_string()),
                picture: None,
            },
        };
        faces.push(ringed(
            index,
            Avatar::new(face, COMPONENT_COMPOSER_TYPING_AVATAR_SIZE).into_any_element(),
        ));
    }
    if others > 0 {
        faces.push(ringed(
            faces.len(),
            with_type(div(), TYPE_CATEGORY)
                .h(length(COMPONENT_COMPOSER_TYPING_AVATAR_SIZE))
                .min_w(length(COMPONENT_COMPOSER_TYPING_AVATAR_SIZE))
                .px(length(COMPONENT_COMPOSER_TYPING_MORE_PADDING_INLINE))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(color(tokens.component_composer_typing_more_background))
                .text_color(color(tokens.component_composer_typing_more_text))
                .font_weight(FontWeight::BOLD)
                .child(
                    strings(cx)
                        .typing()
                        .more_faces(i64::try_from(others).unwrap_or(i64::MAX)),
                )
                .into_any_element(),
        ));
    }
    div()
        .flex_none()
        .h(length(
            COMPONENT_COMPOSER_TYPING_AVATAR_SIZE
                + 2.0 * COMPONENT_COMPOSER_TYPING_AVATAR_RING_WIDTH,
        ))
        .flex()
        .items_center()
        .children(faces)
}

/// Three apricot dots hopping one after the other in a small pill, while someone types; still
/// under reduced motion (ADR-0022 §3).
fn typing_dots(cx: &gpui::App) -> AnyElement {
    let tokens = theme(cx);
    let dot_colour = color(tokens.component_composer_typing_dot_color);
    let dot = move |height: f32, opacity: f32| {
        div()
            .size(length(COMPONENT_COMPOSER_TYPING_DOT_SIZE))
            .rounded_full()
            .bg(dot_colour)
            .opacity(opacity)
            .mt(-length(COMPONENT_COMPOSER_TYPING_DOT_LIFT * height))
            .mb(length(COMPONENT_COMPOSER_TYPING_DOT_LIFT * height))
    };
    let pill = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(length(COMPONENT_COMPOSER_TYPING_DOT_GAP))
        .px(length(COMPONENT_COMPOSER_TYPING_DOTS_PADDING_INLINE))
        .py(length(COMPONENT_COMPOSER_TYPING_DOTS_PADDING_BLOCK))
        .rounded_full()
        .bg(color(tokens.component_composer_typing_dots_background));
    if cx.reduce_motion() {
        let still = COMPONENT_COMPOSER_TYPING_DOT_OPACITY_STILL;
        return pill
            .children((0..3).map(|_| dot(0.0, still)))
            .into_any_element();
    }
    let wave = delay(COMPONENT_COMPOSER_TYPING_DOT_DURATION);
    let stagger_share =
        delay(COMPONENT_COMPOSER_TYPING_DOT_STAGGER).as_secs_f32() / wave.as_secs_f32();
    let (rest, peak) = (
        COMPONENT_COMPOSER_TYPING_DOT_OPACITY_REST,
        COMPONENT_COMPOSER_TYPING_DOT_OPACITY_PEAK,
    );
    pill.with_animation(
        "typing-dots",
        // Capped lower than the app's other endless loops: each frame redraws the conversation,
        // and someone may type for a long while; three small dots hop smoothly at this rate.
        Animation::new(wave)
            .repeat()
            .with_max_fps(TYPING_DOTS_FRAMES_PER_SECOND),
        move |pill, progress| {
            pill.children((0..3_u8).map(|index| {
                let height = typing_dot_height(
                    (progress - f32::from(index) * stagger_share).rem_euclid(1.0),
                );
                dot(height, rest + (peak - rest) * height)
            }))
        },
    )
    .into_any_element()
}

impl ConversationView {
    /// "3 new messages since today at 14:32", while the visit's unread messages are not seen.
    pub(super) fn unread_bar_sentence(&self, cx: &gpui::App) -> Option<String> {
        let channel_id = self.open_channel_id()?;
        let marker = self.visit.unread_marker?;
        let state = self.session.read(cx).state();
        let summary = unread_summary(
            state.messages(channel_id),
            UnreadMarker {
                last_read_message_id: marker.last_read_message_id,
                newest_at_open_message_id: marker.newest_at_open_message_id,
            },
            state.current_user().map(|user| user.id),
            !state.has_older_history(channel_id),
        );
        if summary.count == 0 {
            return None;
        }
        let catalogue = strings(cx);
        let since = message_timestamp_label(
            local_date_time(marker.last_read_message_id.unix_milliseconds()),
            local_date_time(now_unix_milliseconds()),
            catalogue,
        );
        // "Today at" becomes "today at" mid-sentence; dates start with a digit and stay.
        let mut letters = since.chars();
        let since_in_sentence = letters
            .next()
            .map(|first| first.to_lowercase().chain(letters).collect::<String>())
            .unwrap_or_default();
        Some(catalogue.chat().new_messages_since(
            i64::try_from(summary.count).unwrap_or(i64::MAX),
            summary.is_partial,
            &since_in_sentence,
        ))
    }

    /// A word that acts inside a bar ("Mark as read", the jump bar's action): a cream pill
    /// standing on the accent bar.
    fn bar_button(
        id: &'static str,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl IntoElement {
        let view = cx.entity().downgrade();
        Button::new(id, label)
            .variant(ButtonVariant::OnAccent)
            .size(ButtonSize::Small)
            .on_click(move |window, cx| {
                // Gone with the conversation: nothing left to act on.
                let _ = view.update(cx, |view, cx| on_click(view, window, cx));
            })
    }

    fn render_unread_bar(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let sentence = self.unread_bar_sentence(cx)?;
        let tokens = theme(cx);
        let mark_as_read = strings(cx).chat().mark_as_read();
        // Under the call banner when one shows, so both stay readable.
        let top = if self.is_call_banner_shown(cx) {
            super::call_banner::UNREAD_BAR_TOP_UNDER_CALL_BANNER
        } else {
            SPACE_2XS
        };
        Some(
            with_type(div(), TYPE_BODY)
                .id("unread-bar")
                .absolute()
                .top(length(top))
                .left(length(SPACE_MD))
                .right(length(SPACE_MD))
                .min_h(length(COMPONENT_JUMP_BAR_HEIGHT))
                .flex()
                .items_center()
                .justify_between()
                .gap(length(SPACE_XS))
                .pl(length(SPACE_SM))
                .pr(length(SPACE_2XS))
                .rounded(length(COMPONENT_JUMP_BAR_RADIUS))
                .bg(color(tokens.component_jump_bar_background))
                .text_color(color(tokens.component_jump_bar_text))
                .font_weight(FontWeight::SEMIBOLD)
                .child(div().min_w_0().child(sentence))
                .child(Self::bar_button(
                    "mark-as-read",
                    mark_as_read,
                    cx,
                    |view, window, cx| {
                        view.mark_as_read(cx);
                        view.focus_composer(window, cx);
                    },
                ))
                .into_any_element(),
        )
    }

    /// Over the list rather than above it: taking height would move the rows being read. As on
    /// the web (`MessageList.svelte`), it rests on the composer like a tab of the same card: it
    /// covers the typing row and runs a composer radius under the composer's top edge, which
    /// draws over it.
    fn render_jump_bar(&self, _window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.is_at_latest() || self.entries.len() <= 1 {
            return None;
        }
        let channel_id = self.open_channel_id()?;
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let state = self.session.read(cx).state();
        let arrivals = self
            .visit
            .latest_id_when_leaving_present
            .map_or(0, |latest| {
                arrivals_since_leaving_present(
                    state.messages(channel_id),
                    latest,
                    state.current_user().map(|user| user.id),
                )
            });
        let action = if arrivals > 0 {
            catalogue
                .messages()
                .jump_to_present_with_arrivals(i64::try_from(arrivals).unwrap_or(i64::MAX))
        } else {
            catalogue.messages().jump_to_present().to_owned()
        };
        Some(
            with_type(div(), TYPE_BODY)
                .id("jump-bar")
                .absolute()
                .bottom(-length(
                    COMPONENT_COMPOSER_TYPING_HEIGHT + COMPONENT_COMPOSER_RADIUS,
                ))
                .left(length(COMPONENT_COMPOSER_MARGIN_INLINE))
                .right(length(COMPONENT_COMPOSER_MARGIN_INLINE))
                .min_h(length(
                    COMPONENT_JUMP_BAR_HEIGHT + COMPONENT_COMPOSER_RADIUS,
                ))
                .flex()
                .items_center()
                .gap(length(SPACE_XS))
                .pl(length(SPACE_MD))
                .pr(length(SPACE_2XS))
                // The action is a button `2 × space.3xs` shorter than the bar: with `space.2xs`
                // above it and the composer's radius below, the bar shows its 32 px.
                .pt(length(SPACE_2XS))
                .pb(length(COMPONENT_COMPOSER_RADIUS))
                .rounded_t(length(COMPONENT_JUMP_BAR_RADIUS))
                .bg(color(tokens.component_jump_bar_background))
                .text_color(color(tokens.component_jump_bar_text))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(catalogue.messages().viewing_older()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(length(SPACE_2XS))
                        .child(icon(
                            IconName::CaretDown,
                            COMPONENT_JUMP_BAR_ICON_SIZE,
                            color(tokens.component_jump_bar_text),
                        ))
                        .child(Self::bar_button(
                            "jump-to-present",
                            action,
                            cx,
                            |view, window, cx| {
                                view.visit.has_reader_scrolled = true;
                                view.jump_to_present(cx);
                                view.focus_composer(window, cx);
                            },
                        )),
                )
                .into_any_element(),
        )
    }

    /// Who is typing, above the composer (owner's mockup 9A, 2026-12-08): their faces stacked,
    /// the sentence, which wraps and is never cut, then the hopping dots. The row keeps two
    /// lines' height, so nothing moves. Empty while the jump bar covers it, as the web's bar hides
    /// it.
    fn render_typing_line(
        &self,
        is_covered: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let people = if is_covered {
            Vec::new()
        } else {
            self.typing_people(cx)
        };
        let names: Vec<String> = people.iter().map(|person| person.name.clone()).collect();
        let TypingLine { named, others } = typing_line(&names);
        let mut sentence = String::new();
        let mut name_ranges = Vec::new();
        for segment in typing_segments(&names, catalogue) {
            let start = sentence.len();
            sentence.push_str(&segment.text);
            if segment.is_name {
                name_ranges.push((
                    start..sentence.len(),
                    HighlightStyle {
                        color: Some(color(tokens.component_composer_typing_name_text)),
                        font_weight: Some(FontWeight::BOLD),
                        ..HighlightStyle::default()
                    },
                ));
            }
        }
        let faces = typing_faces(&people[..named.len()], others, window, cx);
        with_type(div(), TYPE_TYPING)
            .id("typing-line")
            .flex_none()
            .min_h(length(COMPONENT_COMPOSER_TYPING_HEIGHT))
            // The ring of the first face sits in the inset, as the web's ring is drawn outside.
            .pl(length(
                SPACE_MD - COMPONENT_COMPOSER_TYPING_AVATAR_RING_WIDTH,
            ))
            // The composer's bubble rises beside the line's end: the sentence stops before it.
            .pr(length(SPACE_MD.max(self.composer.read(cx).bubble_room())))
            .flex()
            .items_center()
            .gap(length(COMPONENT_COMPOSER_TYPING_GAP))
            .text_color(color(tokens.component_composer_typing_text))
            .when(!named.is_empty(), |row| {
                row.child(faces)
                    .child(div().min_w_0().flex_shrink_1().child(
                        StyledText::new(SharedString::from(sentence)).with_highlights(name_ranges),
                    ))
                    .child(typing_dots(cx))
            })
    }

    /// The people typing here, in the order they started; someone not known here yet is
    /// "Someone" on their initial's tint.
    fn typing_people(&self, cx: &gpui::App) -> Vec<TypingPerson> {
        if let Some(people) = self.typing_people_cache.borrow().as_ref() {
            return people.clone();
        }
        let people = self.resolve_typing_people(cx);
        self.typing_people_cache.replace(Some(people.clone()));
        people
    }

    fn resolve_typing_people(&self, cx: &gpui::App) -> Vec<TypingPerson> {
        let catalogue = strings(cx);
        let state = self.session.read(cx).state();
        let guild_id = self
            .open_conversation
            .as_ref()
            .and_then(|open| open.guild_id);
        let channel_id = self.open_channel_id();
        self.typing_line_user_ids
            .iter()
            .map(|&user_id| {
                let member = guild_id.and_then(|guild_id| {
                    state
                        .members(guild_id)
                        .iter()
                        .find(|member| member.user.id == user_id)
                        .map(|member| member.user.clone())
                });
                let recipient = || {
                    channel_id
                        .and_then(|channel_id| state.direct_message_channel(channel_id))
                        .and_then(|conversation| {
                            conversation
                                .recipients
                                .iter()
                                .find(|recipient| recipient.id == user_id)
                                .cloned()
                        })
                };
                let user = member.or_else(recipient);
                let name = user.as_ref().map_or_else(
                    || catalogue.common().someone().to_owned(),
                    |user| display_name(user).to_owned(),
                );
                TypingPerson {
                    user_id,
                    name,
                    user,
                }
            })
            .collect()
    }

    /// "Drop to attach to #general" over the whole conversation while files are dragged over it
    /// (`ChatPane.svelte`); a drop anywhere adds them to the composer's tray, which keeps only
    /// files, never a folder's contents. Pointer feedback only: the attach button does the same.
    fn render_drop_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.open_conversation.as_ref()?;
        // Only during a drag: the overlay waits invisible for a file drag to come over it.
        if !cx.has_active_drag() || !self.permissions(open.channel_id, cx).can_attach {
            return None;
        }
        let tokens = theme(cx);
        let chat = strings(cx).chat();
        let is_one_to_one = self
            .session
            .read(cx)
            .state()
            .direct_message_channel(open.channel_id)
            .is_some_and(|conversation| conversation.owner_id.is_none());
        let target = if is_one_to_one {
            format!("@{}", open.label)
        } else {
            open.label.clone()
        };
        let composer = self.composer.clone();
        Some(
            div()
                .id("conversation-drop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p(length(SPACE_MD))
                .bg(color(tokens.component_drop_overlay_scrim))
                .opacity(0.0)
                .can_drop(|dragged, _, _| dragged.is::<ExternalPaths>())
                .drag_over::<ExternalPaths>(|style, _, _, _| style.opacity(1.0))
                .on_drop(move |paths: &ExternalPaths, window, cx| {
                    composer.update(cx, |composer, cx| {
                        composer.attach_files(paths.paths().to_vec(), window, cx);
                    });
                })
                .child(
                    div()
                        .relative()
                        .w_full()
                        .max_w(length(COMPONENT_DROP_OVERLAY_MAX_WIDTH))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(length(COMPONENT_DROP_OVERLAY_GAP))
                        .p(length(COMPONENT_DROP_OVERLAY_PADDING))
                        .rounded(length(COMPONENT_DROP_OVERLAY_RADIUS))
                        .bg(color(tokens.component_drop_overlay_background))
                        .text_color(color(tokens.component_drop_overlay_text))
                        .text_center()
                        .child(
                            div()
                                .absolute()
                                .inset(length(COMPONENT_DROP_OVERLAY_BORDER_INSET))
                                .rounded(length(COMPONENT_DROP_OVERLAY_RADIUS))
                                .border(length(COMPONENT_DROP_OVERLAY_BORDER_WIDTH))
                                .border_dashed()
                                .border_color(color(tokens.component_drop_overlay_text)),
                        )
                        .child(icon(
                            IconName::FileArrowUp,
                            COMPONENT_DROP_OVERLAY_ICON_SIZE,
                            color(tokens.component_drop_overlay_text),
                        ))
                        .child(
                            with_type(div(), TYPE_HEADING_XL).child(chat.drop_to_attach(&target)),
                        )
                        .child(with_type(div(), TYPE_BODY).child(chat.drop_hint())),
                )
                .into_any_element(),
        )
    }

    fn render_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let label = self
            .open_conversation
            .as_ref()
            .map(|open| strings(cx).messages().messages_in(&open.label))
            .unwrap_or_default();
        let view = cx.entity();
        div()
            .id("message-list")
            .role(Role::List)
            .aria_label(SharedString::from(label))
            .key_context(LIST_KEY_CONTEXT)
            .track_focus(&self.list_focus)
            .on_key_down(cx.listener(Self::on_list_key_down))
            .size_full()
            // The web's list ends `space.xs` above the typing row (`MessageList.svelte`, `pb-xs`).
            // Here it pads the list's box: a row's padding would stay measured on the row that
            // was last once another comes.
            .pb(length(SPACE_XS))
            .child(
                list(self.list.clone(), move |index, window, cx| {
                    view.update(cx, |view, cx| view.render_entry(index, window, cx))
                })
                .size_full(),
            )
    }
}

impl Render for ConversationView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Read here: modifier events only reach the focus path, so a Shift pressed or released
        // with focus outside the view would otherwise leave a stale value.
        self.is_shift_held = window.modifiers().shift;
        self.apply_requested_place(window, cx);
        self.follow_gif_settings(cx);
        self.reach_pending_origin(window, cx);
        if let Some((message_id, text, can_reopen)) = self.refused_edit.take() {
            self.composer.update(cx, |composer, cx| {
                composer.give_back_refused_edit(message_id, text, can_reopen, window, cx);
            });
        }
        if self.are_rows_stale {
            self.rebuild_rows(cx);
            if let Some(message_id) = self.pending_reveal.take() {
                self.reveal_message(message_id, window, cx);
            }
            // New rows move the list in its layout (opening, the divider, a page): what follows
            // from where it lands is read once that layout is done.
            cx.defer_in(window, |view, window, cx| view.follow_reading(window, cx));
        }
        self.follow_reading(window, cx);
        let tokens = theme(cx);
        let unread_bar = self.render_unread_bar(window, cx);
        let call_banner = self.render_call_banner(cx);
        let jump_bar = self.render_jump_bar(window, cx);
        let is_jump_bar_shown = jump_bar.is_some();
        let pins_panel = self.render_pins_panel(window, cx);
        let drop_overlay = self.render_drop_overlay(cx);
        // What went well (a forward sent), quietly above the composer; read out by the region below.
        let notice = self.notice.clone().map(|notice| {
            with_type(div(), TYPE_BODY)
                .flex_none()
                .px(length(COMPONENT_COMPOSER_MARGIN_INLINE))
                .py(length(COMPONENT_COMPOSER_ERROR_PADDING_BLOCK))
                .text_color(color(tokens.color_text_secondary))
                .child(notice)
        });
        let action_error = self.action_error.clone().map(|error| {
            div()
                .id("chat-action-error")
                .live_assertive(error.clone())
                .flex_none()
                .px(length(COMPONENT_COMPOSER_MARGIN_INLINE))
                .py(length(COMPONENT_COMPOSER_ERROR_PADDING_BLOCK))
                .child(error_line(
                    error,
                    tokens.component_composer_error_text,
                    COMPONENT_NOTICE_BAR_ICON_SIZE,
                ))
        });
        div()
            .debug_selector(|| "conversation-slot".to_owned())
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .on_modifiers_changed(cx.listener(|view, event: &ModifiersChangedEvent, _, cx| {
                if view.is_shift_held != event.modifiers.shift {
                    view.is_shift_held = event.modifiers.shift;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .debug_selector(|| "message-list".to_owned())
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_list(cx))
                    .children(call_banner)
                    .children(unread_bar)
                    .children(jump_bar),
            )
            .child(self.render_typing_line(is_jump_bar_shown, window, cx))
            .children(notice)
            .children(action_error)
            .child(div().flex_none().child(self.composer.clone()))
            // Copies, new messages and other quiet results, for screen readers only.
            .child(polite_live_region(
                "conversation-announcement",
                self.announcement.clone(),
            ))
            .children(drop_overlay)
            .children(pins_panel)
            .when_some(self.menu.as_ref(), |slot, (menu, _, _)| {
                slot.child(menu.clone())
            })
            .when_some(self.emoji_picker.as_ref(), |slot, open| {
                slot.child(open.picker.clone())
            })
            .when_some(self.confirmation.as_ref(), |slot, (dialog, _)| {
                slot.child(dialog.clone())
            })
            .when_some(self.gif_picker.as_ref(), |slot, (picker, _)| {
                slot.child(picker.clone())
            })
    }
}

#[cfg(test)]
mod tests {
    use super::typing_dot_height;

    #[test]
    fn a_typing_dot_rises_to_its_peak_lands_then_rests_as_on_the_web() {
        assert!(typing_dot_height(0.0).abs() < f32::EPSILON);
        assert!((typing_dot_height(0.3) - 1.0).abs() < f32::EPSILON);
        assert!(typing_dot_height(0.15) > 0.0 && typing_dot_height(0.15) < 1.0);
        assert!(typing_dot_height(0.45) > 0.0 && typing_dot_height(0.45) < 1.0);
        for phase in [0.6, 0.8, 0.999] {
            assert!(typing_dot_height(phase).abs() < f32::EPSILON);
        }
    }
}
