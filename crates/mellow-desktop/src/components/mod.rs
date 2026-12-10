//! Mellow's Dusk primitives for GPUI (DESIGN.md §5–§6, ADR-0051): the web client's components
//! (`web/src/components`) redrawn from the generated tokens, with the same sizes, colours per state,
//! focus ring, motion and keyboard behaviour, and AccessKit roles and names.
//!
//! gpui-component brings the text input; everything visible is drawn here so it looks like Dusk,
//! not like gpui-component's own theme.

/// `Debug` for primitives holding callbacks, views or pictures, which have none: the primitive's
/// name and its id or label are what a log line or a failing test needs.
macro_rules! debug_without_callbacks {
    ($type:ty $(, $field:ident)*) => {
        impl std::fmt::Debug for $type {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter
                    .debug_struct(stringify!($type))
                    $(.field(stringify!($field), &self.$field))*
                    .finish_non_exhaustive()
            }
        }
    };
}

mod avatar;
mod badge;
mod button;
mod choice;
mod dialog;
mod friend_code;
pub mod gallery;
#[cfg(test)]
mod keyboard_tests;
mod live_region;
mod melli;
mod menu;
mod menu_opening;
mod outside_click_dismissal;
mod profile_card;
mod progress;
mod range_field;
mod role_icon;
mod settings_list_status;
mod settings_parts;
mod settings_sheet;
mod status;
mod switch;
mod tabs;
mod text_field;
mod tooltip;
mod track_tabs;
mod unsaved_bar;

use std::collections::HashSet;
use std::sync::Arc;

use gpui::{
    App, BoxShadow, ElementId, FocusHandle, FontWeight, Global, Hsla, InteractiveElement,
    IntoElement, KeyBinding, SharedString, StatefulInteractiveElement, Styled, Svg, Window,
    actions, div, point, svg,
};
use gpui_base::motion::{Easing, Transition, transition};

pub use avatar::{Avatar, AvatarPerson, GroupAvatar, avatar_tint};
pub use badge::{MentionBadge, RoleChip, RoleChips};
pub use button::{
    Button, ButtonSize, ButtonVariant, IconButton, IconButtonColours, IconButtonTone,
};
pub(crate) use button::{
    ButtonColours, LOOPING_ANIMATION_FRAMES_PER_SECOND, icon_wake, lip_shadow, pebble_corners,
};
pub use choice::{ChoiceGroup, ChoiceLegend, ChoiceOption, next_choice_index};
pub use dialog::{ModalDialog, ModalDialogEvent};
pub use friend_code::{FriendCode, FriendCodeCopyState};
pub use live_region::{LiveRegion, assertive_live_region, polite_live_region};
pub use melli::{Melli, MelliState, rest_while_the_messages_scroll};
pub use menu::{
    ContextMenu, MenuAlignment, MenuAnchor, MenuChoice, MenuEntry, MenuHeader, MenuItem,
    MenuItemTone, MenuKey, MenuKeys, MenuOrigin, MenuPlacement, PlacementArea,
    menu_top_next_to_anchor, next_menu_item_index, place_menu, place_menu_in_area,
    popover_position_beside_anchor, popover_position_beside_anchor_in_area,
    typeahead_menu_item_index,
};
pub use menu_opening::{
    bounds_recorder, is_context_menu_keystroke, menu_origin_at_pointer, menu_origin_beside,
    menu_origin_beside_remembered, remembered_bounds,
};
pub use outside_click_dismissal::OutsideClickDismissal;
pub use profile_card::{
    ProfileCardParts, bullet_heading, dotted_rule, presence_pill, profile_banner_veil,
    profile_card, profile_frame_height, profile_tile,
};
pub use progress::ProgressMeter;
pub use range_field::{RangeBounds, RangeField};
pub use role_icon::role_icon;
pub use settings_list_status::{SettingsListStatus, SettingsListStatusKind};
pub use settings_parts::{
    DiskTone, gem, icon_disk, pill_row, settings_card, settings_empty, settings_rule,
};
pub use settings_sheet::{SettingsNavEntry, SettingsNavItem, SettingsSheet, SettingsSheetLabels};
pub use status::{ShownStatus, StatusIndicator};
pub use switch::Switch;
pub use tabs::{Tabs, next_tab_index};
pub use text_field::{PasswordToggle, TextField, sync_text_input_colours};
pub use tooltip::Tooltip;
pub use track_tabs::{TrackTab, TrackTabs};
pub use unsaved_bar::{UnsavedChangesBar, UnsavedChangesLabels, shake_offset};

use crate::theme::icons::IconName;
use crate::theme::tokens::{
    MOTION_DURATION_FAST, MOTION_EASING_STANDARD, SIZE_FOCUS_RING_OFFSET, SIZE_FOCUS_RING_WIDTH,
    ShadowLayer, TypeToken,
};
use crate::theme::{animation_duration, color, length};

/// What a primitive runs when it is activated: a click, Enter or Space.
pub type ActivationHandler = Arc<dyn Fn(&mut Window, &mut App) + 'static>;

/// Applies a composite type token (DESIGN.md §2.4). GPUI has no letter spacing yet, so the four
/// tracked display tokens lose their tracking (a documented gap).
pub fn with_type<E: Styled>(element: E, token: TypeToken) -> E {
    let family = token.font_family.first().copied().unwrap_or_default();
    element
        .font_family(family)
        .text_size(length(token.font_size))
        .line_height(length(token.font_size * token.line_height))
        .font_weight(FontWeight(f32::from(token.font_weight)))
}

/// The cursor over something the pointer drags: the system's open hand, closed while dragging.
/// Windows has no grabbing hands (GPUI shows the arrow for them), so the pointing hand says it
/// there.
#[must_use]
pub fn grab_cursor(is_grabbing: bool) -> gpui::CursorStyle {
    if cfg!(target_os = "windows") {
        gpui::CursorStyle::PointingHand
    } else if is_grabbing {
        gpui::CursorStyle::ClosedHand
    } else {
        gpui::CursorStyle::OpenHand
    }
}

/// A shadow token as GPUI box shadows.
#[must_use]
pub fn shadow(layers: &[ShadowLayer]) -> Vec<BoxShadow> {
    layers
        .iter()
        .map(|layer| BoxShadow {
            color: color(layer.color),
            offset: point(
                length(layer.offset_x).to_pixels(DEFAULT_REM),
                length(layer.offset_y).to_pixels(DEFAULT_REM),
            ),
            blur_radius: length(layer.blur).to_pixels(DEFAULT_REM),
            spread_radius: length(layer.spread).to_pixels(DEFAULT_REM),
            inset: false,
        })
        .collect()
}

// shortcut: shadows are fixed pixels while every other length is in rems, so a zoomed window keeps
// 100 % shadows; upgrade when zoom lands (DESIGN.md §7.5) by reading the window's rem size.
const DEFAULT_REM: gpui::Pixels = gpui::px(16.0);

/// A Phosphor icon tinted like text, as the web's `Icon.svelte` (DESIGN.md §2.9).
#[must_use]
pub fn icon(name: IconName, size: f32, tint: Hsla) -> Svg {
    svg()
        .path(name.asset_path())
        .flex_none()
        .size(length(size))
        .text_color(tint)
}

/// Keyboard focus only, as CSS `:focus-visible`: a click does not draw the ring.
#[must_use]
pub fn is_focus_visible(focus_handle: &FocusHandle, window: &Window) -> bool {
    focus_handle.is_focused(window) && window.last_input_was_keyboard()
}

/// The focus ring (DESIGN.md §7.2): 2 px of `color.focus`, 2 px away from the element, following
/// its radius concentrically. A child of the element, so the element must not clip its overflow.
#[must_use]
pub fn focus_ring(element_radius: f32, cx: &App) -> impl IntoElement {
    focus_ring_in(element_radius, color(crate::theme::theme(cx).color_focus))
}

/// The focus ring in `ring_colour`: on the media stage, the dark theme's in both themes.
#[must_use]
pub fn focus_ring_in(element_radius: f32, ring_colour: Hsla) -> impl IntoElement {
    focus_ring_around(gpui::Corners::all(element_radius), ring_colour)
}

/// The focus ring around an element whose corners differ (an icon button's pebble).
#[must_use]
pub fn focus_ring_around(
    element_corners: gpui::Corners<f32>,
    ring_colour: Hsla,
) -> impl IntoElement {
    let distance = SIZE_FOCUS_RING_WIDTH + SIZE_FOCUS_RING_OFFSET;
    let outside = -length(distance);
    div()
        .absolute()
        .top(outside)
        .left(outside)
        .right(outside)
        .bottom(outside)
        .rounded_tl(length(element_corners.top_left + distance))
        .rounded_tr(length(element_corners.top_right + distance))
        .rounded_br(length(element_corners.bottom_right + distance))
        .rounded_bl(length(element_corners.bottom_left + distance))
        .border(length(SIZE_FOCUS_RING_WIDTH))
        .border_color(ring_colour)
}

/// The ring drawn inside an element, for rows a scrolling list would clip (`focus-ring-inset`).
#[must_use]
pub fn inset_focus_ring(element_radius: f32, cx: &App) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .rounded(length(element_radius))
        .border(length(SIZE_FOCUS_RING_WIDTH))
        .border_color(color(crate::theme::theme(cx).color_focus))
}

/// A token's cubic Bézier curve as an easing.
#[must_use]
pub fn easing(curve: [f32; 4]) -> Easing {
    let [x1, y1, x2, y2] = curve;
    Easing::CubicBezier { x1, y1, x2, y2 }
}

/// `transition-colors duration-fast ease-standard`: a colour moving towards its new value over
/// 120 ms, at once under reduced motion. Frames are requested only while it moves.
pub fn colour_transition(id: ElementId, target: Hsla, window: &mut Window, cx: &mut App) -> Hsla {
    let policy = Transition::new(animation_duration(MOTION_DURATION_FAST, cx))
        .easing(easing(MOTION_EASING_STANDARD));
    colour_transition_with(id, target, policy, window, cx)
}

/// A colour moving towards its new value with `policy`, through RGB: `gpui-base` eases an `Hsla`
/// channel by channel, so grey to apricot swept the hue through green and yellow.
pub fn colour_transition_with(
    id: ElementId,
    target: Hsla,
    policy: Transition,
    window: &mut Window,
    cx: &mut App,
) -> Hsla {
    transition(id, RgbColour(target.to_rgb()), policy, window, cx)
        .0
        .into()
}

/// A colour eased in RGB, for [`colour_transition_with`].
#[derive(Clone, Copy, PartialEq)]
struct RgbColour(gpui::Rgba);

impl gpui_base::animation::Lerp for RgbColour {
    fn lerp(&self, target: &Self, progress: f32) -> Self {
        let channel = |from: f32, to: f32| from + (to - from) * progress;
        Self(gpui::Rgba {
            r: channel(self.0.r, target.0.r),
            g: channel(self.0.g, target.0.g),
            b: channel(self.0.b, target.0.b),
            a: channel(self.0.a, target.0.a),
        })
    }
}

/// A child id under a primitive's own id, for the state it keeps between frames.
#[must_use]
pub fn child_id(parent: &ElementId, name: &'static str) -> ElementId {
    ElementId::NamedChild(Arc::new(parent.clone()), SharedString::new_static(name))
}

/// Whether the pointer is over the element, remembered between frames (set by `on_hover`).
pub fn remembered_hover(id: &ElementId, window: &mut Window, cx: &mut App) -> gpui::Entity<bool> {
    window.use_keyed_state(child_id(id, "hover"), cx, |_, _| false)
}

/// Whether the row with `id` is pointed at or holds focus, read before the row is built: the
/// hover area of the avatars and icons it shows (`Avatar.svelte`). The row must keep its hover
/// with [`remembered_hover`] and its focus with [`remembered_focus_handle`], under that same id.
pub fn is_row_hovered_or_focused(id: &ElementId, window: &mut Window, cx: &mut App) -> bool {
    *remembered_hover(id, window, cx).read(cx)
        || remembered_focus_handle(id, window, cx).contains_focused(window, cx)
}

/// The rows pointed at now, for rows built while a session is borrowed, where [`remembered_hover`]
/// (which needs `&mut App`) cannot be reached. Only rows under the pointer are kept.
#[derive(Default)]
struct PointedPictureRows(HashSet<ElementId>);

impl Global for PointedPictureRows {}

/// Whether the row with `id`, tracked by [`track_picture_row_pointer`], is pointed at: the hover
/// area of the animated avatar it shows (`Avatar.svelte`).
#[must_use]
pub fn is_picture_row_pointed_at(id: &ElementId, cx: &App) -> bool {
    cx.try_global::<PointedPictureRows>()
        .is_some_and(|rows| rows.0.contains(id))
}

/// Tracks the pointer over a row with id `id` for [`is_picture_row_pointed_at`], drawing the view
/// again when it enters or leaves. The row must not have an `on_hover` of its own.
pub fn track_picture_row_pointer<E: StatefulInteractiveElement>(
    row: E,
    id: ElementId,
    window: &Window,
) -> E {
    let view = window.current_view();
    row.on_hover(move |is_hovered, _, cx| {
        let rows = &mut cx.default_global::<PointedPictureRows>().0;
        let has_changed = if *is_hovered {
            rows.insert(id.clone())
        } else {
            rows.remove(&id)
        };
        if has_changed {
            cx.notify(view);
        }
    })
}

/// A focus handle that lives as long as the element keeps being drawn.
pub fn remembered_focus_handle(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    window
        .use_keyed_state(child_id(id, "focus"), cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone()
        .tab_stop(true)
}

actions!(
    mellow_components,
    [
        /// Tab: the next control, as browsers do.
        FocusNextControl,
        /// Shift+Tab: the previous control.
        FocusPreviousControl
    ]
);

/// Tab and Shift+Tab move between controls; GPUI leaves those keys to the app.
pub fn bind_tab_navigation(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", FocusNextControl, None),
        KeyBinding::new("shift-tab", FocusPreviousControl, None),
    ]);
}

/// Handles Tab and Shift+Tab on a window's root element. Actions travel from the focused element
/// up, so the root must track a focus handle that holds focus while nothing else does.
pub fn with_tab_navigation<E: InteractiveElement>(element: E, root_focus: &FocusHandle) -> E {
    element
        .track_focus(root_focus)
        .on_action(|_: &FocusNextControl, window, cx| window.focus_next(cx))
        .on_action(|_: &FocusPreviousControl, window, cx| window.focus_prev(cx))
}

/// Tab inside a modal layer (dialog, drawer): the next control, back to the first after the last.
pub fn focus_next_inside(container: &FocusHandle, window: &mut Window, cx: &mut App) {
    window.focus_next(cx);
    if !container.contains_focused(window, cx) {
        window.focus(container, cx);
        window.focus_next(cx);
    }
}

/// Shift+Tab inside a modal layer: the previous control, round to the last from the first.
pub fn focus_previous_inside(container: &FocusHandle, window: &mut Window, cx: &mut App) {
    window.focus_prev(cx);
    if container.contains_focused(window, cx) && !container.is_focused(window) {
        return;
    }
    // Walks the layer's own Tab stops to its last one.
    window.focus(container, cx);
    let mut last_inside = None;
    loop {
        window.focus_next(cx);
        let focused = window.focused(cx);
        if !container.contains_focused(window, cx) || focused == last_inside {
            break;
        }
        last_inside = focused;
    }
    if let Some(last_inside) = last_inside {
        window.focus(&last_inside, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui_base::animation::Lerp;

    use super::RgbColour;

    #[test]
    fn a_colour_halfway_from_grey_to_apricot_is_a_warm_grey_not_green() {
        let grey = RgbColour(gpui::rgb(0x00c4_bec8));
        let apricot = RgbColour(gpui::rgb(0x00f2_a46e));
        let halfway = grey.lerp(&apricot, 0.5).0;
        assert!(
            halfway.r > halfway.g && halfway.g > halfway.b,
            "{halfway:?}"
        );
    }
}
