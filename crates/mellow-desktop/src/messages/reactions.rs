//! `MessageReactions.svelte` (DESIGN.md §5.4, owner's mockup A, 2026-12-08): reaction pills
//! under a message, the emoji in a small disc and the count, each pill on its lip, the reader's own
//! in apricot; activating one asks the host to add or take back the reader's reaction, and its
//! count pops. After them, a dashed Add reaction pill opens the host's emoji picker.

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::sync::Arc;

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, AnyView, App, Bounds, ElementId,
    InteractiveElement as _, IntoElement, MouseButton, ObjectFit, ParentElement as _, Pixels,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _,
    Toggled, Window, div, img, prelude::FluentBuilder as _,
};
use gpui_base::motion::{Spring, spring};
use mellow_client_core::DownloadableFile;
use mellow_client_core::interface_sounds::InterfaceSound;
use mellow_client_core::shared_logic::custom_emoji::{ReactionAppearance, reaction_appearance};
use mellow_protocol::{CustomEmoji, ReactionSummary, Snowflake};

use super::{picture_animation, picture_for_box};
use crate::components::{
    Tooltip, bounds_recorder, child_id, colour_transition, easing, focus_ring, icon,
    is_focus_visible, lip_shadow, remembered_bounds, remembered_focus_handle, remembered_hover,
    with_type,
};
use crate::i18n::{self, Strings};
use crate::interface_sounds::play_interface_sound;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_BUTTON_LIFT_SPRING_DAMPING, COMPONENT_BUTTON_LIFT_SPRING_RESPONSE,
    COMPONENT_CUSTOM_EMOJI_MISSING_BORDER_WIDTH, COMPONENT_CUSTOM_EMOJI_MISSING_RADIUS,
    COMPONENT_REACTION_ADD_BADGE_ICON_SIZE, COMPONENT_REACTION_ADD_BADGE_SIZE,
    COMPONENT_REACTION_ADD_BORDER_WIDTH, COMPONENT_REACTION_ADD_ICON_SIZE,
    COMPONENT_REACTION_ADD_WIDTH, COMPONENT_REACTION_COUNT_POP_DURATION,
    COMPONENT_REACTION_COUNT_POP_RISE, COMPONENT_REACTION_DISC_SIZE, COMPONENT_REACTION_EMOJI_SIZE,
    COMPONENT_REACTION_GAP, COMPONENT_REACTION_HEIGHT, COMPONENT_REACTION_LIP_HEIGHT,
    COMPONENT_REACTION_LIP_HEIGHT_HOVER, COMPONENT_REACTION_LIP_HEIGHT_PRESSED,
    COMPONENT_REACTION_LIST_GAP, COMPONENT_REACTION_MARGIN_TOP, COMPONENT_REACTION_PADDING_END,
    COMPONENT_REACTION_PADDING_START, COMPONENT_REACTION_PILL_RADIUS, FONT_WEIGHT_EXTRABOLD,
    MOTION_EASING_STANDARD, MOTION_PRESS_OFFSET, SPACE_3XS, TYPE_BUTTON,
};
use crate::theme::{animation_duration, color, length, theme};

/// What a pill reports when it is activated: the reaction's stored key.
pub type ReactionToggleHandler = Arc<dyn Fn(&str, &mut Window, &mut App) + 'static>;
/// The tooltip a pill shows: who reacted, which the host may have to ask the instance for.
pub type ReactionTooltipBuilder = Arc<dyn Fn(&ReactionPill, &mut App) -> AnyView + 'static>;
/// Add reaction: the host opens its emoji picker beside the button, drawn at these bounds.
pub type AddReactionHandler = Arc<dyn Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static>;

/// The add button, and whether it shows (the row is hovered or holds focus, or its picker is
/// open); hidden, it keeps its room so the pills do not move.
#[derive(Clone)]
pub struct AddReactionButton {
    pub on_add: AddReactionHandler,
    pub is_shown: bool,
}

/// One reaction as a pill shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactionPill {
    pub key: String,
    pub appearance: ReactionAppearance,
    pub count: u32,
    pub is_mine: bool,
}

/// The message's reactions, each with how its emoji shows.
#[must_use]
pub fn reaction_pills<S: BuildHasher>(
    reactions: &[ReactionSummary],
    custom_emojis: &HashMap<Snowflake, CustomEmoji, S>,
) -> Vec<ReactionPill> {
    reactions
        .iter()
        .map(|reaction| ReactionPill {
            key: reaction.emoji.clone(),
            appearance: reaction_appearance(&reaction.emoji, custom_emojis),
            count: reaction.count,
            is_mine: reaction.me,
        })
        .collect()
}

/// The emoji's name for people: itself, `:name:`, or "a deleted emoji".
fn appearance_label(appearance: &ReactionAppearance, strings: Strings) -> String {
    match appearance {
        ReactionAppearance::Unicode(emoji) => emoji.clone(),
        ReactionAppearance::Custom(emoji) => format!(":{}:", emoji.name),
        ReactionAppearance::Deleted => strings.reactions().deleted_emoji().to_owned(),
    }
}

#[derive(IntoElement)]
pub struct MessageReactions {
    id: ElementId,
    pills: Vec<ReactionPill>,
    /// Joining an existing reaction: the reader sees the message's history.
    can_join: bool,
    on_toggle: Option<ReactionToggleHandler>,
    tooltip: Option<ReactionTooltipBuilder>,
    add_button: Option<AddReactionButton>,
    /// The message drew before: a pill that comes now pops, as a changed count does.
    pops_new_pills: bool,
}

impl MessageReactions {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, pills: Vec<ReactionPill>) -> Self {
        Self {
            id: id.into(),
            pills,
            can_join: true,
            on_toggle: None,
            tooltip: None,
            add_button: None,
            pops_new_pills: false,
        }
    }

    /// Whether a pill that was not there before pops (`was_drawn_before` of the message).
    #[must_use]
    pub fn pops_new_pills(mut self, pops_new_pills: bool) -> Self {
        self.pops_new_pills = pops_new_pills;
        self
    }

    /// Add reaction after the pills, where the reader may start a new one.
    #[must_use]
    pub fn add_button(mut self, add_button: Option<AddReactionButton>) -> Self {
        self.add_button = add_button;
        self
    }

    #[must_use]
    pub fn can_join(mut self, can_join: bool) -> Self {
        self.can_join = can_join;
        self
    }

    #[must_use]
    pub fn on_toggle(mut self, handler: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Arc::new(handler));
        self
    }

    /// Names who reacted on hover and focus instead of the pill's label (`MessageReactions`'
    /// tooltip).
    #[must_use]
    pub fn tooltip(mut self, builder: Option<ReactionTooltipBuilder>) -> Self {
        self.tooltip = builder;
        self
    }
}

impl RenderOnce for MessageReactions {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let strings = i18n::strings(cx);
        let pills: Vec<_> = self
            .pills
            .into_iter()
            .map(|pill| {
                let id = ElementId::NamedChild(Arc::new(self.id.clone()), pill.key.clone().into());
                // A deleted emoji's reaction can still be joined and taken back (ADR-0028).
                let is_usable = pill.is_mine || self.can_join;
                render_pill(
                    id,
                    pill,
                    PillState {
                        is_usable,
                        pops_when_new: self.pops_new_pills,
                    },
                    PillHandlers {
                        on_toggle: self.on_toggle.clone(),
                        tooltip: self.tooltip.clone(),
                    },
                    strings,
                    window,
                    cx,
                )
            })
            .collect();
        let add_button = self
            .add_button
            .map(|add_button| render_add_button(&self.id, add_button, strings, window, cx));
        div()
            .id(self.id)
            .role(Role::List)
            .aria_label(strings.reactions().reactions())
            .when(!pills.is_empty(), |list| {
                list.mt(length(COMPONENT_REACTION_MARGIN_TOP))
            })
            .flex()
            .flex_wrap()
            .items_center()
            .gap(length(COMPONENT_REACTION_LIST_GAP))
            .children(pills)
            .children(add_button)
    }
}

/// Add reaction's glyph (owner's mockup A, 2026-12-08): the smiley with a small apricot round
/// holding a "+" on its top trailing edge; the hover bar draws it too.
pub fn add_reaction_glyph(tint: gpui::Hsla, cx: &App) -> impl IntoElement {
    let tokens = theme(cx);
    div()
        .relative()
        .flex_none()
        .size(length(COMPONENT_REACTION_ADD_ICON_SIZE))
        .child(icon(
            IconName::Smiley,
            COMPONENT_REACTION_ADD_ICON_SIZE,
            tint,
        ))
        .child(
            div()
                .absolute()
                .top(length(-SPACE_3XS))
                .right(length(-SPACE_3XS))
                .flex()
                .items_center()
                .justify_center()
                .size(length(COMPONENT_REACTION_ADD_BADGE_SIZE))
                .rounded_full()
                .bg(color(tokens.component_reaction_add_badge_background))
                .child(icon(
                    IconName::Plus,
                    COMPONENT_REACTION_ADD_BADGE_ICON_SIZE,
                    color(tokens.component_reaction_add_badge_icon),
                )),
        )
}

/// `data-add-reaction`: a dashed pill with the smiley that opens the picker.
fn render_add_button(
    list_id: &ElementId,
    add_button: AddReactionButton,
    strings: Strings,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let tokens = theme(cx);
    let id = child_id(list_id, "add");
    let bounds = remembered_bounds(&id, window, cx);
    let AddReactionButton { on_add, is_shown } = add_button;
    // Hidden, it leaves the Tab order too, as the web's `invisible` does.
    let focus_handle = remembered_focus_handle(&id, window, cx).tab_stop(is_shown);
    let hover = remembered_hover(&id, window, cx);
    let is_hovered = *hover.read(cx) && is_shown;
    let is_ring_shown = is_focus_visible(&focus_handle, window);
    let label: SharedString = strings.reactions().add_reaction().into();
    let tint = colour_transition(
        child_id(&id, "icon"),
        color(if is_hovered {
            tokens.component_reaction_add_icon_hover
        } else {
            tokens.component_reaction_add_icon
        }),
        window,
        cx,
    );
    let border = colour_transition(
        child_id(&id, "border"),
        color(if is_hovered {
            tokens.component_reaction_add_border_hover
        } else {
            tokens.component_reaction_add_border
        }),
        window,
        cx,
    );
    // It rises as the pills do, without a lip to stand on.
    let rise = lift(&id, is_hovered, false, window, cx).max(0.0)
        * (COMPONENT_REACTION_LIP_HEIGHT_HOVER - COMPONENT_REACTION_LIP_HEIGHT);
    let tooltip = label.clone();
    div()
        .id(id)
        // Hidden, it keeps its room but leaves the accessibility tree (the web's `invisible`).
        .when(is_shown, |button| {
            button.role(Role::Button).aria_label(label)
        })
        .track_focus(&focus_handle)
        .relative()
        .top(length(-rise))
        .flex()
        .items_center()
        .justify_center()
        .w(length(COMPONENT_REACTION_ADD_WIDTH))
        .h(length(COMPONENT_REACTION_HEIGHT))
        .rounded(length(COMPONENT_REACTION_PILL_RADIUS))
        .border(length(COMPONENT_REACTION_ADD_BORDER_WIDTH))
        .border_dashed()
        .border_color(border)
        .when(!is_shown, |button| button.opacity(0.0))
        .cursor_pointer()
        .tooltip(move |_, cx| Tooltip::view(tooltip.clone(), cx))
        .tooltip_show_delay(Tooltip::show_delay())
        .on_hover(move |is_hovered, _, cx| {
            hover.update(cx, |remembered, cx| {
                *remembered = *is_hovered;
                cx.notify();
            });
        })
        .on_click({
            let bounds = bounds.clone();
            move |_, window, cx| {
                if let Some(drawn) = bounds.read(cx).filter(|_| is_shown) {
                    play_interface_sound(InterfaceSound::Press, cx);
                    on_add(drawn, window, cx);
                }
            }
        })
        .child(add_reaction_glyph(tint, cx))
        .child(bounds_recorder(bounds))
        .when(is_ring_shown, |button| {
            button.child(focus_ring(COMPONENT_REACTION_PILL_RADIUS, cx))
        })
        .into_any_element()
}

/// A reaction's emoji at the pill's size: the character, the server emoji's picture, or a dashed
/// outline for a deleted one.
/// A reaction's key drawn `size` wide: also a role menu option's emoji (ADR-0069).
pub(crate) fn reaction_emoji(
    appearance: &ReactionAppearance,
    size: f32,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let tokens = theme(cx);
    match appearance {
        ReactionAppearance::Custom(emoji) => img(picture_for_box(
            DownloadableFile::Icon(emoji.id),
            size,
            size,
            picture_animation(cx),
            window,
        ))
        .flex_none()
        .size(length(size))
        .object_fit(ObjectFit::Contain)
        .into_any_element(),
        ReactionAppearance::Unicode(emoji) => div()
            .flex_none()
            .text_size(length(size))
            .line_height(length(size))
            .child(emoji.clone())
            .into_any_element(),
        // A dashed outline where the deleted emoji's picture was, as the web's `ReactionEmoji`.
        ReactionAppearance::Deleted => div()
            .flex_none()
            .size(length(size))
            .rounded(length(COMPONENT_CUSTOM_EMOJI_MISSING_RADIUS))
            .border(length(COMPONENT_CUSTOM_EMOJI_MISSING_BORDER_WIDTH))
            .border_dashed()
            .border_color(color(tokens.component_custom_emoji_missing_border))
            .into_any_element(),
    }
}

/// What a pill's activation and tooltip ask of the host.
#[derive(Clone)]
struct PillHandlers {
    on_toggle: Option<ReactionToggleHandler>,
    tooltip: Option<ReactionTooltipBuilder>,
}

/// Where a pill stands, on the filled buttons' spring: 1 risen under the pointer, -1 pressed
/// down, 0 at rest. Reduced motion keeps the press but drops the rise.
fn lift(
    id: &ElementId,
    is_hovered: bool,
    is_pressed: bool,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let target = if is_pressed {
        -1.0_f32
    } else if is_hovered && !cx.reduce_motion() {
        1.0
    } else {
        0.0
    };
    spring(
        child_id(id, "lift"),
        target,
        Spring::new(animation_duration(
            COMPONENT_BUTTON_LIFT_SPRING_RESPONSE,
            cx,
        ))
        .with_damping(COMPONENT_BUTTON_LIFT_SPRING_DAMPING),
        window,
        cx,
    )
}

/// How much lip shows under a pill standing at `lift`.
fn lip_height(lift: f32) -> f32 {
    let travel = if lift >= 0.0 {
        COMPONENT_REACTION_LIP_HEIGHT_HOVER - COMPONENT_REACTION_LIP_HEIGHT
    } else {
        COMPONENT_REACTION_LIP_HEIGHT - COMPONENT_REACTION_LIP_HEIGHT_PRESSED
    };
    (COMPONENT_REACTION_LIP_HEIGHT + travel * lift).max(0.0)
}

/// Whether `id` was drawn in an earlier frame, noting that it is drawn in this one.
pub fn was_drawn_before(id: &ElementId, window: &mut Window, cx: &mut App) -> bool {
    let drawn = window.use_keyed_state(id.clone(), cx, |_, _| false);
    let was_drawn = *drawn.read(cx);
    if !was_drawn {
        drawn.update(cx, |drawn, _| *drawn = true);
    }
    was_drawn
}

/// How many times the pill's count has popped: once each time it changes, and once as the pill
/// comes when `pops_when_new` (its message drew before).
fn count_pops(
    id: &ElementId,
    count: u32,
    pops_when_new: bool,
    window: &mut Window,
    cx: &mut App,
) -> u32 {
    let drawn_count = window.use_keyed_state(child_id(id, "drawn-count"), cx, |_, _| None::<u32>);
    let pops = window.use_keyed_state(child_id(id, "pops"), cx, |_, _| 0_u32);
    let previous = *drawn_count.read(cx);
    if previous != Some(count) {
        drawn_count.update(cx, |drawn, _| *drawn = Some(count));
        if previous.is_some() || pops_when_new {
            pops.update(cx, |pops, _| *pops += 1);
        }
    }
    *pops.read(cx)
}

/// The count, hopping up as it changes (GPUI cannot scale text in place, so where the web grows
/// it, it rises and settles).
fn count_element(id: &ElementId, count: u32, pops: u32, cx: &App) -> AnyElement {
    let count = div().relative().child(count.to_string());
    if pops == 0 || cx.reduce_motion() {
        return count.into_any_element();
    }
    let duration = Duration::from_millis(COMPONENT_REACTION_COUNT_POP_DURATION.0);
    let curve = easing(MOTION_EASING_STANDARD);
    count
        .with_animation(
            // A new id per pop restarts the animation.
            ElementId::NamedChild(Arc::new(child_id(id, "pop")), pops.to_string().into()),
            Animation::new(duration),
            move |count, progress| {
                let eased = curve.sample(progress);
                // Up to the rise at 40 %, a slight dip below at 70 %, then home.
                let offset = if eased < 0.4 {
                    -COMPONENT_REACTION_COUNT_POP_RISE * eased / 0.4
                } else if eased < 0.7 {
                    -COMPONENT_REACTION_COUNT_POP_RISE
                        + (COMPONENT_REACTION_COUNT_POP_RISE + MOTION_PRESS_OFFSET) * (eased - 0.4)
                            / 0.3
                } else {
                    MOTION_PRESS_OFFSET * (1.0 - eased) / 0.3
                };
                count.top(length(offset))
            },
        )
        .into_any_element()
}

/// Whether a pill can be pressed, and whether it pops as it comes.
#[derive(Debug, Clone, Copy)]
struct PillState {
    is_usable: bool,
    pops_when_new: bool,
}

/// Follows the left button on `pill`, so it sinks while held.
fn track_press(
    pill: gpui::Stateful<gpui::Div>,
    press: gpui::Entity<bool>,
) -> gpui::Stateful<gpui::Div> {
    let set = |press: &gpui::Entity<bool>, is_pressed: bool, cx: &mut App| {
        press.update(cx, |pressed, cx| {
            if *pressed != is_pressed {
                *pressed = is_pressed;
                cx.notify();
            }
        });
    };
    let (down, up, up_out) = (press.clone(), press.clone(), press);
    pill.on_mouse_down(MouseButton::Left, move |_, _, cx| set(&down, true, cx))
        .on_mouse_up(MouseButton::Left, move |_, _, cx| set(&up, false, cx))
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| set(&up_out, false, cx))
}

fn render_pill(
    id: ElementId,
    pill: ReactionPill,
    state: PillState,
    handlers: PillHandlers,
    strings: Strings,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let PillHandlers { on_toggle, tooltip } = handlers;
    let PillState {
        is_usable,
        pops_when_new,
    } = state;
    let tokens = theme(cx);
    let focus_handle = remembered_focus_handle(&id, window, cx);
    let hover = remembered_hover(&id, window, cx);
    let press = window.use_keyed_state(child_id(&id, "press"), cx, |_, _| false);
    let is_hovered = *hover.read(cx) && is_usable;
    let is_pressed = is_hovered && *press.read(cx);
    let (background, text, lip, disc) = if pill.is_mine {
        (
            tokens.component_reaction_pill_background_me,
            tokens.component_reaction_pill_text_me,
            tokens.component_reaction_pill_lip_me,
            tokens.component_reaction_disc_background_me,
        )
    } else {
        (
            tokens.component_reaction_pill_background,
            tokens.component_reaction_pill_text,
            tokens.component_reaction_pill_lip,
            tokens.component_reaction_disc_background,
        )
    };
    let background = colour_transition(child_id(&id, "background"), color(background), window, cx);
    let lip = colour_transition(child_id(&id, "lip"), color(lip), window, cx);
    let disc = colour_transition(child_id(&id, "disc"), color(disc), window, cx);
    let text = colour_transition(child_id(&id, "text"), color(text), window, cx);
    let lift = lift(&id, is_hovered, is_pressed, window, cx);
    let lip_height = lip_height(lift);
    let pops = count_pops(&id, pill.count, pops_when_new, window, cx);
    let label = appearance_label(&pill.appearance, strings);
    let count = i64::from(pill.count);
    let accessible_label: SharedString = strings.reactions().chip(&label, count).into();
    let emoji = reaction_emoji(&pill.appearance, COMPONENT_REACTION_EMOJI_SIZE, window, cx);
    let count_element = count_element(&id, pill.count, pops, cx);
    let tooltip_pill = pill.clone();
    let key = pill.key;
    let is_ring_shown = is_focus_visible(&focus_handle, window);
    let pill_element = with_type(div(), TYPE_BUTTON)
        .id(id)
        .role(Role::Button)
        .aria_label(accessible_label.clone())
        .aria_toggled(if pill.is_mine {
            Toggled::True
        } else {
            Toggled::False
        })
        .track_focus(&focus_handle)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(length(COMPONENT_REACTION_GAP))
        .h(length(COMPONENT_REACTION_HEIGHT))
        .pl(length(COMPONENT_REACTION_PADDING_START))
        .pr(length(COMPONENT_REACTION_PADDING_END))
        .rounded(length(COMPONENT_REACTION_PILL_RADIUS))
        .bg(background)
        // It stands on its lip: risen onto a taller one, sunk onto a thinner one, its lower edge
        // staying put.
        .top(length(COMPONENT_REACTION_LIP_HEIGHT - lip_height))
        .shadow(lip_shadow(lip, lip_height, window.rem_size()))
        .text_color(text)
        .font_weight(gpui::FontWeight(f32::from(FONT_WEIGHT_EXTRABOLD)))
        .when(is_usable, gpui::Styled::cursor_pointer)
        .tooltip(move |_, cx| match &tooltip {
            Some(tooltip) => tooltip(&tooltip_pill, cx),
            None => Tooltip::view(accessible_label.clone(), cx),
        })
        .tooltip_show_delay(Tooltip::show_delay())
        .on_hover(move |is_hovered, _, cx| {
            hover.update(cx, |remembered, cx| {
                *remembered = *is_hovered;
                cx.notify();
            });
        })
        .on_click(move |_, window, cx| {
            if let Some(on_toggle) = on_toggle.as_ref().filter(|_| is_usable) {
                on_toggle(&key, window, cx);
            }
        })
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(length(COMPONENT_REACTION_DISC_SIZE))
                .rounded_full()
                .bg(disc)
                .child(emoji),
        )
        .child(count_element)
        .when(is_ring_shown, |pill| {
            pill.child(focus_ring(COMPONENT_REACTION_PILL_RADIUS, cx))
        });
    track_press(pill_element, press).into_any_element()
}

impl std::fmt::Debug for AddReactionButton {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AddReactionButton")
            .field("is_shown", &self.is_shown)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for MessageReactions {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MessageReactions")
            .field("id", &self.id)
            .field("pills", &self.pills.len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;

    #[test]
    fn pills_keep_the_order_counts_and_the_readers_own_reactions() {
        let party = CustomEmoji {
            id: Snowflake::from_raw(500),
            name: "party".into(),
            is_animated: false,
        };
        let custom = HashMap::from([(party.id, party.clone())]);
        let reactions = [
            ReactionSummary {
                emoji: "👍".into(),
                count: 3,
                me: true,
            },
            ReactionSummary {
                emoji: ":500".into(),
                count: 1,
                me: false,
            },
            ReactionSummary {
                emoji: ":999".into(),
                count: 2,
                me: false,
            },
        ];
        let pills = reaction_pills(&reactions, &custom);
        assert_eq!(pills[0].count, 3);
        assert!(pills[0].is_mine);
        assert_eq!(pills[1].appearance, ReactionAppearance::Custom(party));
        assert_eq!(pills[2].appearance, ReactionAppearance::Deleted);
        let english = Strings::new(Language::English);
        assert_eq!(appearance_label(&pills[1].appearance, english), ":party:");
        assert_eq!(
            appearance_label(&pills[2].appearance, english),
            english.reactions().deleted_emoji()
        );
    }
}
