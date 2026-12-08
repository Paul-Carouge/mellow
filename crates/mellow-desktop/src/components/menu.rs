//! `ContextMenu.svelte`, `menu-keyboard.ts`, `menu-placement.ts` and `popover-placement.ts`
//! (DESIGN.md §6.33): the one menu, placed at the pointer or next to the element that opened it,
//! kept inside the window, dropping in (or lifting in when above). Arrows wrap, Home and End jump,
//! a letter moves to the next item starting with it (accents ignored), Esc and a click outside
//! close it, and focus goes back to the opener.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, App, Bounds, BoxShadow, Context, DismissEvent, ElementId,
    EventEmitter, FocusHandle, Focusable, Hsla, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ParentElement as _, Pixels, Point, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, anchored, canvas, deferred, div,
    fill, point, prelude::FluentBuilder as _, px, size,
};
use mellow_client_core::interface_sounds::InterfaceSound;
use mellow_client_core::shared_logic::search_text::fold_for_search;

use super::{
    ActivationHandler, FocusNextControl, FocusPreviousControl, ShownStatus, StatusIndicator,
    easing, icon, inset_focus_ring, shadow, with_type,
};
use crate::interface_sounds::play_interface_sound;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_ACTION_BAR_BUTTON_SIZE, COMPONENT_ACTION_BAR_ICON_SIZE,
    COMPONENT_BUTTON_DISABLED_OPACITY, COMPONENT_CONTEXT_MENU_BORDER_WIDTH,
    COMPONENT_CONTEXT_MENU_ITEM_HEIGHT, COMPONENT_CONTEXT_MENU_ITEM_ICON_SIZE,
    COMPONENT_CONTEXT_MENU_ITEM_PADDING_INLINE, COMPONENT_CONTEXT_MENU_ITEM_RADIUS,
    COMPONENT_CONTEXT_MENU_MAX_WIDTH, COMPONENT_CONTEXT_MENU_MIN_WIDTH,
    COMPONENT_CONTEXT_MENU_PADDING, COMPONENT_CONTEXT_MENU_RADIUS,
    COMPONENT_CONTEXT_MENU_SEPARATOR_HEIGHT, COMPONENT_CONTEXT_MENU_SEPARATOR_MARGIN_BLOCK,
    COMPONENT_CONTEXT_MENU_SEPARATOR_MARGIN_INLINE, COMPONENT_CONTEXT_MENU_VIEWPORT_MARGIN,
    COMPONENT_REACTION_BORDER_WIDTH, COMPONENT_REACTION_RADIUS, COMPONENT_STATUS_SIZE_MENU,
    COMPONENT_VOICE_PANEL_CARET_SIZE, COMPONENT_VOICE_PANEL_PILL_PADDING_BLOCK,
    COMPONENT_VOICE_PANEL_PILL_PADDING_INLINE, COMPONENT_VOICE_PANEL_SIGNAL_ICON_SIZE,
    COMPONENT_VOICE_PANEL_STOP_HEIGHT, MOTION_DURATION_FAST, MOTION_EASING_ENTER, SPACE_2XS,
    SPACE_3XS, SPACE_SM, SPACE_XS, TYPE_BADGE, TYPE_BODY_SM, TYPE_BUTTON, TYPE_MENU_ITEM,
    ThemeTokens,
};
use crate::theme::tokens::{
    COMPONENT_CHANNEL_ROW_SELECTED_NOTCH_HEIGHT, COMPONENT_CHANNEL_ROW_UNREAD_PILL_WIDTH,
    COMPONENT_CHAT_HEADER_ROUND_LIP_HEIGHT, COMPONENT_USER_PANEL_MENU_CHECK_ICON_SIZE,
    COMPONENT_USER_PANEL_MENU_CHECK_LIP_HEIGHT, COMPONENT_USER_PANEL_MENU_CHECK_SIZE,
    COMPONENT_USER_PANEL_MENU_LEAD_ICON_SIZE, COMPONENT_USER_PANEL_MENU_LEAD_SIZE,
    COMPONENT_USER_PANEL_MENU_PADDING, COMPONENT_USER_PANEL_MENU_PADDING_TOP,
    COMPONENT_USER_PANEL_MENU_RADIUS, COMPONENT_USER_PANEL_MENU_ROW_GAP,
    COMPONENT_USER_PANEL_MENU_ROW_MIN_HEIGHT, COMPONENT_USER_PANEL_MENU_ROW_PADDING_END,
    COMPONENT_USER_PANEL_MENU_ROW_PADDING_START, COMPONENT_USER_PANEL_MENU_RULE_DOT_SIZE,
    COMPONENT_USER_PANEL_MENU_RULE_HEIGHT, COMPONENT_USER_PANEL_MENU_RULE_SPACING,
    COMPONENT_USER_PANEL_MENU_TAB_DOT_SIZE, COMPONENT_USER_PANEL_MENU_TAB_HEIGHT,
    COMPONENT_USER_PANEL_MENU_TAB_INSET, COMPONENT_USER_PANEL_MENU_TAB_PADDING_END,
    COMPONENT_USER_PANEL_MENU_TAB_PADDING_START,
};
use crate::theme::{color, length, theme, token_pixel_scale};

// ---- Keyboard (menu-keyboard.ts) ----

/// The item a key moves to, or `None` for keys a menu does not handle. From nowhere, Up lands on
/// the last item.
#[must_use]
pub fn next_menu_item_index(key: &str, current: Option<usize>, item_count: usize) -> Option<usize> {
    if item_count == 0 {
        return None;
    }
    match key {
        "down" => Some(current.map_or(0, |index| (index + 1) % item_count)),
        "up" => Some(current.map_or(item_count - 1, |index| {
            (index + item_count - 1) % item_count
        })),
        "home" => Some(0),
        "end" => Some(item_count - 1),
        _ => None,
    }
}

/// Type-ahead: the next item after the current one whose label starts with the typed character,
/// wrapping; typing it again cycles through the items that share it. `None` when none does or the
/// key is not one visible character.
#[must_use]
pub fn typeahead_menu_item_index(
    typed: &str,
    current: Option<usize>,
    labels: &[SharedString],
) -> Option<usize> {
    let mut characters = typed.chars();
    let (Some(character), None) = (characters.next(), characters.next()) else {
        return None;
    };
    if character.is_whitespace() || character.is_control() || labels.is_empty() {
        return None;
    }
    let folded = fold_for_search(typed);
    let start = current.map_or(0, |index| index + 1);
    (0..labels.len())
        .map(|step| (start + step) % labels.len())
        .find(|&index| fold_for_search(labels[index].trim()).starts_with(&folded))
}

// ---- Placement (menu-placement.ts, popover-placement.ts) ----

/// An element's edges in the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuAnchor {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

/// Which of the element's edges the menu lines up with; `Stretch` makes it at least as wide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAlignment {
    Start,
    End,
    Stretch,
}

/// What opened the menu: a pointer at a point (right-click), or an element (a button, or the
/// focused item for Shift+F10 and the Menu key).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MenuOrigin {
    Point {
        x: f32,
        y: f32,
    },
    Anchor {
        bounds: MenuAnchor,
        alignment: MenuAlignment,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuPlacement {
    pub top: f32,
    pub left: f32,
    /// A stretched menu's least width (its element's).
    pub minimum_width: Option<f32>,
    /// Opened above its origin: it lifts in rather than drops in.
    pub is_above: bool,
}

/// Below the element when the window has room, else above it, never past the window's top.
#[must_use]
pub fn menu_top_next_to_anchor(
    anchor_top: f32,
    anchor_bottom: f32,
    menu_height: f32,
    viewport_height: f32,
    gap: f32,
) -> f32 {
    let top_when_below = anchor_bottom + gap;
    if top_when_below + menu_height <= viewport_height {
        top_when_below
    } else {
        (anchor_top - gap - menu_height).max(0.0)
    }
}

fn clamp_into_window(start: f32, size: f32, limit: f32, margin: f32) -> f32 {
    start.min(limit - size - margin).max(margin)
}

/// The menu's top-left corner in the window (`placeMenu`). `gap` separates it from an element;
/// `margin` is the least room it keeps from the window's edges when it opens at a point.
#[must_use]
pub fn place_menu(
    origin: MenuOrigin,
    menu: (f32, f32),
    viewport: (f32, f32),
    gap: f32,
    margin: f32,
) -> MenuPlacement {
    let (menu_width, menu_height) = menu;
    let (viewport_width, viewport_height) = viewport;
    match origin {
        MenuOrigin::Point { x, y } => {
            // Down and to the trailing side of the pointer, as desktop menus open; flipped back
            // over the pointer when that side has no room, then kept inside the window.
            let fits_right = x + menu_width + margin <= viewport_width;
            let fits_below = y + menu_height + margin <= viewport_height;
            let top = clamp_into_window(
                if fits_below { y } else { y - menu_height },
                menu_height,
                viewport_height,
                margin,
            );
            MenuPlacement {
                top,
                left: clamp_into_window(
                    if fits_right { x } else { x - menu_width },
                    menu_width,
                    viewport_width,
                    margin,
                ),
                minimum_width: None,
                is_above: top < y,
            }
        }
        MenuOrigin::Anchor { bounds, alignment } => {
            let top = menu_top_next_to_anchor(
                bounds.top,
                bounds.bottom,
                menu_height,
                viewport_height,
                gap,
            );
            let is_above = top < bounds.top;
            match alignment {
                MenuAlignment::Stretch => {
                    let minimum_width = bounds.right - bounds.left;
                    MenuPlacement {
                        top,
                        left: clamp_into_window(
                            bounds.left,
                            menu_width.max(minimum_width),
                            viewport_width,
                            0.0,
                        ),
                        minimum_width: Some(minimum_width),
                        is_above,
                    }
                }
                MenuAlignment::End => MenuPlacement {
                    top,
                    left: (bounds.right - menu_width).max(0.0),
                    minimum_width: None,
                    is_above,
                },
                MenuAlignment::Start => MenuPlacement {
                    top,
                    left: clamp_into_window(bounds.left, menu_width, viewport_width, 0.0),
                    minimum_width: None,
                    is_above,
                },
            }
        }
    }
}

/// A picker popover beside the button that opened it (`popoverPositionBesideAnchor`): its right
/// edge on the button's, below when there is room, else above, inside the window.
#[must_use]
pub fn popover_position_beside_anchor(
    anchor: MenuAnchor,
    panel: (f32, f32),
    viewport: (f32, f32),
    gap: f32,
) -> (f32, f32) {
    let top = menu_top_next_to_anchor(anchor.top, anchor.bottom, panel.1, viewport.1, gap);
    let left = (anchor.right - panel.0).max(0.0).min(viewport.0 - panel.0);
    (top, left.max(0.0))
}

/// The part of the window menus and popovers stay inside, in the unit of the placement: the
/// content under Mellow's title band and inside its frame (`window_chrome::client_content_bounds`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacementArea {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl PlacementArea {
    /// The window's content area, in window pixels times `unit_per_pixel`.
    #[must_use]
    pub fn of_window_content(window: &Window, unit_per_pixel: f32) -> Self {
        let bounds = crate::window_chrome::client_content_bounds(window);
        Self {
            left: f32::from(bounds.origin.x) * unit_per_pixel,
            top: f32::from(bounds.origin.y) * unit_per_pixel,
            width: f32::from(bounds.size.width) * unit_per_pixel,
            height: f32::from(bounds.size.height) * unit_per_pixel,
        }
    }

    fn anchor_inside(self, anchor: MenuAnchor) -> MenuAnchor {
        MenuAnchor {
            top: anchor.top - self.top,
            bottom: anchor.bottom - self.top,
            left: anchor.left - self.left,
            right: anchor.right - self.left,
        }
    }
}

/// `place_menu` inside an area of the window; origin and placement in window coordinates.
#[must_use]
pub fn place_menu_in_area(
    origin: MenuOrigin,
    menu: (f32, f32),
    area: PlacementArea,
    gap: f32,
    margin: f32,
) -> MenuPlacement {
    let origin_inside = match origin {
        MenuOrigin::Point { x, y } => MenuOrigin::Point {
            x: x - area.left,
            y: y - area.top,
        },
        MenuOrigin::Anchor { bounds, alignment } => MenuOrigin::Anchor {
            bounds: area.anchor_inside(bounds),
            alignment,
        },
    };
    let placement = place_menu(origin_inside, menu, (area.width, area.height), gap, margin);
    MenuPlacement {
        top: placement.top + area.top,
        left: placement.left + area.left,
        ..placement
    }
}

/// `popover_position_beside_anchor` inside an area of the window, in window coordinates.
#[must_use]
pub fn popover_position_beside_anchor_in_area(
    anchor: MenuAnchor,
    panel: (f32, f32),
    area: PlacementArea,
    gap: f32,
) -> (f32, f32) {
    let (top, left) = popover_position_beside_anchor(
        area.anchor_inside(anchor),
        panel,
        (area.width, area.height),
        gap,
    );
    (top + area.top, left + area.left)
}

// ---- The menu ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItemTone {
    Normal,
    /// Discord's highlighted "Invite people".
    Accent,
    /// Comes last, after a separator.
    Danger,
}

/// A choice among several in a menu (the user card's statuses): the status shape leads, a check
/// marks the current one, and screen readers hear a radio item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuChoice {
    pub status: ShownStatus,
    pub is_checked: bool,
}

#[derive(Clone)]
pub struct MenuItem {
    pub label: SharedString,
    pub icon: IconName,
    pub choice: Option<MenuChoice>,
    /// An on/off item (a quick reaction already given): checked shows the check mark.
    pub is_checked: Option<bool>,
    /// Said after the label by screen readers ("You won't get notifications").
    pub description: Option<SharedString>,
    pub tone: MenuItemTone,
    /// The action's own shortcut, for screen readers ("Control+K").
    pub key_shortcuts: Option<SharedString>,
    pub is_disabled: bool,
    /// Shown muted after the label, with a chevron: the row leads to its choices (the share
    /// menu's "Quality  1080p · 30 fps >").
    pub value: Option<SharedString>,
    /// Drawn as a soft red pill across the menu (the share menu's Stop sharing).
    pub is_stop_pill: bool,
    /// Its icon before the label, as a way back ("Back to the share options").
    pub is_icon_leading: bool,
    /// Runs after the menu closed and gave focus back.
    pub on_select: ActivationHandler,
}

impl MenuItem {
    #[must_use]
    pub fn new(
        label: impl Into<SharedString>,
        icon: IconName,
        on_select: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            icon,
            choice: None,
            is_checked: None,
            description: None,
            tone: MenuItemTone::Normal,
            key_shortcuts: None,
            is_disabled: false,
            value: None,
            is_stop_pill: false,
            is_icon_leading: false,
            on_select: Arc::new(on_select),
        }
    }

    /// One of a set of choices, the current one checked.
    #[must_use]
    pub fn choice(
        label: impl Into<SharedString>,
        status: ShownStatus,
        is_checked: bool,
        on_select: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            choice: Some(MenuChoice { status, is_checked }),
            ..Self::new(label, IconName::Check, on_select)
        }
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// `Some` makes it an on/off item, heard as checked or not.
    #[must_use]
    pub fn checked(mut self, is_checked: Option<bool>) -> Self {
        self.is_checked = is_checked;
        self
    }

    #[must_use]
    pub fn tone(mut self, tone: MenuItemTone) -> Self {
        self.tone = tone;
        self
    }

    #[must_use]
    pub fn key_shortcuts(mut self, key_shortcuts: impl Into<SharedString>) -> Self {
        self.key_shortcuts = Some(key_shortcuts.into());
        self
    }

    #[must_use]
    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    /// The row's current value, after the label with a chevron: it opens the value's choices.
    #[must_use]
    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// A soft red pill across the menu, its icon before the label.
    #[must_use]
    pub fn stop_pill(mut self) -> Self {
        self.is_stop_pill = true;
        self
    }

    /// Its icon before the label instead of after it.
    #[must_use]
    pub fn icon_leading(mut self) -> Self {
        self.is_icon_leading = true;
        self
    }
}

/// Draws a menu's header (the share menu's beating dot and "Your screen").
pub type MenuHeader = Arc<dyn Fn(&mut Window, &mut App) -> gpui::AnyElement>;

#[derive(Clone)]
pub enum MenuEntry {
    Item(MenuItem),
    Separator,
    /// Words under the item before them, not an item: a tip, or a warning with its sign.
    Note {
        text: SharedString,
        is_warning: bool,
    },
    /// A heading drawn by the host, not an item.
    Header(MenuHeader),
}

/// A key of the row above a menu's items (a message's quick reactions, DESIGN.md §5.4): a glyph
/// drawn like a reaction chip, on or off, heard as a checkable item.
#[derive(Clone)]
pub struct MenuKey {
    /// The emoji drawn on the key.
    pub glyph: SharedString,
    /// What screen readers hear ("React with 👍").
    pub label: SharedString,
    /// Already given: drawn as the reader's own reaction, and a press takes it back.
    pub is_checked: bool,
    /// Runs after the menu closed and gave focus back.
    pub on_select: ActivationHandler,
}

/// The row of keys above a menu's items, and the name screen readers hear for it ("Add
/// reaction").
#[derive(Debug, Clone, Default)]
pub struct MenuKeys {
    pub label: SharedString,
    pub keys: Vec<MenuKey>,
}

/// The row of keys, with the room the row takes around its keys.
fn quick_keys_height(keys: &[MenuKey]) -> f32 {
    if keys.is_empty() {
        0.0
    } else {
        COMPONENT_ACTION_BAR_BUTTON_SIZE + 2.0 * SPACE_2XS
    }
}

/// The bubble's height from its tokens: a row with a hint shows it on a second line.
fn estimated_bubble_height(entries: &[MenuEntry]) -> f32 {
    let line = |token: crate::theme::tokens::TypeToken| token.font_size * token.line_height;
    let rows: f32 = entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Item(item) if item.description.is_some() => {
                COMPONENT_USER_PANEL_MENU_ROW_MIN_HEIGHT
                    .max(line(TYPE_MENU_ITEM) + line(TYPE_BODY_SM) + 2.0 * SPACE_2XS)
            }
            MenuEntry::Item(_) | MenuEntry::Header(_) => COMPONENT_USER_PANEL_MENU_ROW_MIN_HEIGHT,
            MenuEntry::Separator => COMPONENT_USER_PANEL_MENU_RULE_HEIGHT + 2.0 * SPACE_2XS,
            MenuEntry::Note { .. } => note_height(),
        })
        .sum();
    rows + COMPONENT_USER_PANEL_MENU_PADDING_TOP
        + COMPONENT_USER_PANEL_MENU_PADDING
        + 2.0 * COMPONENT_CONTEXT_MENU_BORDER_WIDTH
}

/// A note's height, taken as two lines of small text (a longer one makes the menu grow upwards or
/// downwards from its estimated place, still kept inside the window).
fn note_height() -> f32 {
    2.0 * TYPE_BODY_SM.font_size * TYPE_BODY_SM.line_height + SPACE_2XS
}

/// The menu's height from its tokens: every row has a fixed height, so it is known before layout.
fn estimated_menu_height(keys: &[MenuKey], entries: &[MenuEntry]) -> f32 {
    let rows: f32 = entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Item(item) if item.is_stop_pill => {
                COMPONENT_VOICE_PANEL_STOP_HEIGHT + 2.0 * SPACE_2XS
            }
            MenuEntry::Item(_) | MenuEntry::Header(_) => COMPONENT_CONTEXT_MENU_ITEM_HEIGHT,
            MenuEntry::Separator => {
                COMPONENT_CONTEXT_MENU_SEPARATOR_HEIGHT
                    + 2.0 * COMPONENT_CONTEXT_MENU_SEPARATOR_MARGIN_BLOCK
            }
            MenuEntry::Note { .. } => note_height(),
        })
        .sum();
    quick_keys_height(keys)
        + rows
        + 2.0 * (COMPONENT_CONTEXT_MENU_PADDING + COMPONENT_CONTEXT_MENU_BORDER_WIDTH)
}

/// An open menu. The host keeps the entity while it is open, renders it anywhere (it draws itself
/// above everything, at its place) and drops it on `DismissEvent`.
pub struct ContextMenu {
    label: SharedString,
    /// The row of keys above the items; empty for most menus.
    keys: Vec<MenuKey>,
    keys_label: SharedString,
    entries: Vec<MenuEntry>,
    focus_handle: FocusHandle,
    opener: Option<FocusHandle>,
    placement: MenuPlacement,
    /// The item keyboard focus is on, drawn with the ring.
    highlighted_index: Option<usize>,
    hovered_index: Option<usize>,
    /// The key keyboard focus is on; when set, no item is highlighted.
    highlighted_key: Option<usize>,
    hovered_key: Option<usize>,
    /// The bubble's tab on its top edge (the status menu, owner's mockup 2026-12-07): `Some`
    /// draws pill rows with their lead in a round and a dotted rule for each separator.
    bubble_tab: Option<SharedString>,
    /// Drawn over modal dialogs too (the screen picker's chips open the share's menus).
    is_over_dialogs: bool,
}

impl EventEmitter<DismissEvent> for ContextMenu {}

impl Focusable for ContextMenu {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl ContextMenu {
    /// Opens at `origin` and takes focus. A menu opened by a pointer at a point focuses itself
    /// with no item chosen, as desktop menus do; from a button or the keyboard, the first item
    /// takes focus. `opener` gets focus back when the menu closes.
    pub fn open(
        label: impl Into<SharedString>,
        entries: Vec<MenuEntry>,
        origin: MenuOrigin,
        opener: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::open_with_quick_keys(
            label,
            MenuKeys::default(),
            entries,
            origin,
            opener,
            window,
            cx,
        )
    }

    /// As [`Self::open`], with a row of `keys` above the items (a message's quick reactions).
    /// Left and Right move between the keys, Down goes to the first item and Up from the first
    /// item comes back to the keys.
    pub fn open_with_quick_keys(
        label: impl Into<SharedString>,
        keys: MenuKeys,
        entries: Vec<MenuEntry>,
        origin: MenuOrigin,
        opener: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let rem_size = window.rem_size();
        let in_window = |pixels: f32| f32::from(length(pixels).to_pixels(rem_size));
        let placement = place_menu_in_area(
            origin,
            (
                in_window(COMPONENT_CONTEXT_MENU_MIN_WIDTH),
                in_window(estimated_menu_height(&keys.keys, &entries)),
            ),
            PlacementArea::of_window_content(window, 1.0),
            0.0,
            in_window(COMPONENT_CONTEXT_MENU_VIEWPORT_MARGIN),
        );
        // A menu (right-click, Shift+F10) takes a profile hover card's place at once.
        crate::profile_surfaces::close_profile_hover_card(cx);
        play_interface_sound(InterfaceSound::Open, cx);
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let highlighted_index = match origin {
            MenuOrigin::Point { .. } => None,
            MenuOrigin::Anchor { .. } => Some(0),
        };
        Self {
            label: label.into(),
            keys: keys.keys,
            keys_label: keys.label,
            entries,
            focus_handle,
            opener,
            placement,
            highlighted_index,
            hovered_index: None,
            highlighted_key: None,
            hovered_key: None,
            bubble_tab: None,
            is_over_dialogs: false,
        }
    }

    /// Drawn over a modal dialog, for a menu one of its controls opens.
    #[must_use]
    pub fn over_dialogs(mut self) -> Self {
        self.is_over_dialogs = true;
        self
    }

    /// As [`Self::open`], drawn as a bubble named by `tab` on its top edge (the user card's
    /// status menu). The tab is drawn only: the menu's `label` is what screen readers hear.
    pub fn open_as_bubble(
        label: impl Into<SharedString>,
        tab: impl Into<SharedString>,
        entries: Vec<MenuEntry>,
        origin: MenuOrigin,
        opener: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut menu = Self::open(label, entries, origin, opener, window, cx);
        let rem_size = window.rem_size();
        let in_window = |pixels: f32| f32::from(length(pixels).to_pixels(rem_size));
        // Its rows are taller than a plain menu's, so it is placed again from its own height.
        menu.placement = place_menu_in_area(
            origin,
            (
                in_window(COMPONENT_CONTEXT_MENU_MIN_WIDTH),
                in_window(estimated_bubble_height(&menu.entries)),
            ),
            PlacementArea::of_window_content(window, 1.0),
            0.0,
            in_window(COMPONENT_CONTEXT_MENU_VIEWPORT_MARGIN),
        );
        menu.bubble_tab = Some(tab.into());
        menu
    }

    fn items(&self) -> impl Iterator<Item = &MenuItem> {
        self.entries.iter().filter_map(|entry| match entry {
            MenuEntry::Item(item) => Some(item),
            MenuEntry::Separator | MenuEntry::Note { .. } | MenuEntry::Header(_) => None,
        })
    }

    /// The item keyboard focus is on.
    #[must_use]
    pub fn highlighted_index(&self) -> Option<usize> {
        self.highlighted_index
    }

    /// The key of the row above the items that keyboard focus is on.
    #[must_use]
    pub fn highlighted_key(&self) -> Option<usize> {
        self.highlighted_key
    }

    /// Closes, giving focus back to the opener first.
    pub fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        play_interface_sound(InterfaceSound::Close, cx);
        if let Some(opener) = self.opener.as_ref() {
            window.focus(opener, cx);
        }
        cx.emit(DismissEvent);
    }

    fn choose(&mut self, item_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.items().nth(item_index).cloned() else {
            return;
        };
        if item.is_disabled {
            return;
        }
        self.dismiss(window, cx);
        (item.on_select)(window, cx);
    }

    fn choose_key(&mut self, key_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.keys.get(key_index).cloned() else {
            return;
        };
        self.dismiss(window, cx);
        (key.on_select)(window, cx);
    }

    /// Keys while focus is on the row of keys: `true` when handled.
    fn on_key_in_quick_keys(
        &mut self,
        key: &str,
        key_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key_count = self.keys.len();
        match key {
            "left" => self.highlighted_key = Some((key_index + key_count - 1) % key_count),
            "right" => self.highlighted_key = Some((key_index + 1) % key_count),
            "home" => self.highlighted_key = Some(0),
            "end" => self.highlighted_key = Some(key_count - 1),
            "down" if self.items().next().is_some() => {
                self.highlighted_key = None;
                self.highlighted_index = Some(0);
            }
            "enter" | "space" => {
                self.choose_key(key_index, window, cx);
                return true;
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let item_count = self.items().count();
        if keystroke.modifiers.modified() && !keystroke.modifiers.shift {
            return;
        }
        if keystroke.key == "escape" {
            cx.stop_propagation();
            self.dismiss(window, cx);
            return;
        }
        if let Some(key_index) = self.highlighted_key
            && self.on_key_in_quick_keys(&keystroke.key, key_index, window, cx)
        {
            cx.stop_propagation();
            return;
        }
        // Up from the first item, or Left or Right before any item, reaches the row of keys.
        let is_up_from_first_item = keystroke.key == "up" && self.highlighted_index == Some(0);
        let is_sideways_from_nowhere =
            matches!(keystroke.key.as_str(), "left" | "right") && self.highlighted_index.is_none();
        if !self.keys.is_empty() && (is_up_from_first_item || is_sideways_from_nowhere) {
            cx.stop_propagation();
            self.highlighted_index = None;
            self.highlighted_key = Some(0);
            cx.notify();
            return;
        }
        match keystroke.key.as_str() {
            "enter" | "space" => {
                cx.stop_propagation();
                if let Some(index) = self.highlighted_index {
                    self.choose(index, window, cx);
                }
                return;
            }
            _ => {}
        }
        let next = next_menu_item_index(&keystroke.key, self.highlighted_index, item_count)
            .or_else(|| {
                let labels: Vec<SharedString> =
                    self.items().map(|item| item.label.clone()).collect();
                keystroke.key_char.as_deref().and_then(|typed| {
                    typeahead_menu_item_index(typed, self.highlighted_index, &labels)
                })
            });
        if let Some(next) = next {
            cx.stop_propagation();
            // A letter typed on the row of keys moves to its item too.
            self.highlighted_key = None;
            self.highlighted_index = Some(next);
            cx.notify();
        }
    }
}

/// Text and fill of an item at rest, and under the pointer or keyboard focus.
fn item_colours(tone: MenuItemTone, is_active: bool, tokens: &ThemeTokens) -> (Hsla, Option<Hsla>) {
    match (tone, is_active) {
        (MenuItemTone::Danger, true) => (
            color(tokens.component_context_menu_danger_text_focus),
            Some(color(tokens.component_context_menu_danger_background_focus)),
        ),
        (MenuItemTone::Danger, false) => (color(tokens.component_context_menu_danger_text), None),
        (_, true) => (
            color(tokens.component_context_menu_item_text_focus),
            Some(color(tokens.component_context_menu_item_background_focus)),
        ),
        (MenuItemTone::Accent, false) => (color(tokens.component_context_menu_accent_text), None),
        (MenuItemTone::Normal, false) => (color(tokens.component_context_menu_item_text), None),
    }
}

impl ContextMenu {
    /// The row of keys above the items, drawn as the message's reaction chips (the web phone
    /// sheet's `MessageMenuQuickReactions.svelte`, at the desktop's 32 px).
    fn render_quick_keys(&self, window: &Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let tokens = theme(cx);
        let is_keyboard_focus = window.last_input_was_keyboard();
        let keys = self.keys.iter().enumerate().map(|(index, key)| {
            let is_highlighted = self.highlighted_key == Some(index);
            let is_lit = is_highlighted || self.hovered_key == Some(index);
            let (background, border) = if key.is_checked {
                (
                    tokens.component_reaction_background_me,
                    tokens.component_reaction_border_me,
                )
            } else if is_lit {
                (
                    tokens.component_reaction_background_hover,
                    tokens.component_reaction_border_hover,
                )
            } else {
                (
                    tokens.component_reaction_background,
                    tokens.component_reaction_border,
                )
            };
            div()
                .id(ElementId::named_usize("menu-key", index))
                .role(Role::MenuItemCheckBox)
                .aria_label(key.label.clone())
                .aria_toggled(if key.is_checked {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .when(
                    is_highlighted,
                    gpui::StatefulInteractiveElement::aria_active_descendant,
                )
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(length(COMPONENT_ACTION_BAR_BUTTON_SIZE))
                .rounded(length(COMPONENT_REACTION_RADIUS))
                .border(length(COMPONENT_REACTION_BORDER_WIDTH))
                .border_color(color(border))
                .bg(color(background))
                .text_size(length(COMPONENT_ACTION_BAR_ICON_SIZE))
                .line_height(length(COMPONENT_ACTION_BAR_ICON_SIZE))
                .cursor_pointer()
                .on_hover(cx.listener(move |menu, is_hovered: &bool, _, cx| {
                    menu.hovered_key = if *is_hovered {
                        Some(index)
                    } else {
                        menu.hovered_key.filter(|hovered| *hovered != index)
                    };
                    cx.notify();
                }))
                .on_click(cx.listener(move |menu, _, window, cx| {
                    menu.choose_key(index, window, cx);
                }))
                .child(key.glyph.clone())
                .when(is_highlighted && is_keyboard_focus, |key| {
                    key.child(inset_focus_ring(COMPONENT_REACTION_RADIUS, cx))
                })
        });
        div()
            .id("menu-keys")
            .role(Role::Group)
            .aria_label(self.keys_label.clone())
            .flex()
            .gap(length(SPACE_XS))
            .px(length(COMPONENT_CONTEXT_MENU_ITEM_PADDING_INLINE))
            .py(length(SPACE_2XS))
            .children(keys)
            .into_any_element()
    }
}

impl Render for ContextMenu {
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme(cx);
        let is_keyboard_focus = window.last_input_was_keyboard();
        let is_bubble = self.bubble_tab.is_some();
        let mut item_index = 0;
        let rows: Vec<gpui::AnyElement> = self
            .entries
            .iter()
            .map(|entry| match entry {
                MenuEntry::Separator if is_bubble => bubble_rule(cx).into_any_element(),
                MenuEntry::Separator => div()
                    .flex_none()
                    .mx(length(COMPONENT_CONTEXT_MENU_SEPARATOR_MARGIN_INLINE))
                    .my(length(COMPONENT_CONTEXT_MENU_SEPARATOR_MARGIN_BLOCK))
                    .h(length(COMPONENT_CONTEXT_MENU_SEPARATOR_HEIGHT))
                    .bg(color(tokens.component_context_menu_separator))
                    .into_any_element(),
                MenuEntry::Note { text, is_warning } => {
                    note_row(text.clone(), *is_warning, cx).into_any_element()
                }
                MenuEntry::Header(header) => header(window, cx),
                MenuEntry::Item(item) => {
                    let index = item_index;
                    item_index += 1;
                    let is_highlighted = self.highlighted_index == Some(index);
                    let is_active = is_highlighted || self.hovered_index == Some(index);
                    let choice = item.choice;
                    let is_checked = item.is_checked;
                    with_type(div(), TYPE_MENU_ITEM)
                        .id(ElementId::named_usize("menu-item", index))
                        .role(if choice.is_some() {
                            Role::MenuItemRadio
                        } else if is_checked.is_some() {
                            Role::MenuItemCheckBox
                        } else {
                            Role::MenuItem
                        })
                        .aria_label(item.label.clone())
                        .when_some(item.description.clone(), |row, description| {
                            row.aria_description(description)
                        })
                        .when_some(choice, |row, choice| {
                            row.aria_toggled(if choice.is_checked {
                                Toggled::True
                            } else {
                                Toggled::False
                            })
                        })
                        .when_some(is_checked, |row, is_checked| {
                            row.aria_toggled(if is_checked {
                                Toggled::True
                            } else {
                                Toggled::False
                            })
                        })
                        .when_some(item.key_shortcuts.clone(), |row, shortcuts| {
                            row.aria_keyshortcuts(shortcuts)
                        })
                        .when(
                            is_highlighted,
                            gpui::StatefulInteractiveElement::aria_active_descendant,
                        )
                        .when(item.is_disabled, |row| {
                            row.opacity(COMPONENT_BUTTON_DISABLED_OPACITY)
                        })
                        .when(!item.is_disabled, gpui::Styled::cursor_pointer)
                        .on_hover(cx.listener(move |menu, is_hovered: &bool, _, cx| {
                            menu.hovered_index = if *is_hovered {
                                Some(index)
                            } else {
                                menu.hovered_index.filter(|hovered| *hovered != index)
                            };
                            cx.notify();
                        }))
                        .on_click(cx.listener(move |menu, _, window, cx| {
                            menu.choose(index, window, cx);
                        }))
                        .map(|row| {
                            if item.is_stop_pill {
                                stop_pill_row(
                                    row,
                                    item,
                                    is_active,
                                    is_highlighted && is_keyboard_focus,
                                    window,
                                    cx,
                                )
                            } else if is_bubble {
                                bubble_row(
                                    row,
                                    item,
                                    is_active,
                                    is_highlighted && is_keyboard_focus,
                                    window,
                                    cx,
                                )
                            } else {
                                plain_row(
                                    row,
                                    item,
                                    is_active,
                                    is_highlighted && is_keyboard_focus,
                                    cx,
                                )
                            }
                        })
                        .into_any_element()
                }
            })
            .collect();

        let quick_keys = (!self.keys.is_empty()).then(|| self.render_quick_keys(window, cx));

        let is_above = self.placement.is_above;
        let drop_distance = SPACE_2XS;
        let card = div()
            .id("context-menu")
            .role(Role::Menu)
            .aria_label(self.label.clone())
            .track_focus(&self.focus_handle)
            .key_context("ContextMenu")
            .on_key_down(cx.listener(Self::on_key_down))
            // Tab is bound to these actions, and bindings run before key-down listeners.
            .on_action(cx.listener(|menu, _: &FocusNextControl, window, cx| {
                menu.dismiss(window, cx);
            }))
            .on_action(cx.listener(|menu, _: &FocusPreviousControl, window, cx| {
                menu.dismiss(window, cx);
            }))
            .on_mouse_down_out(cx.listener(|menu, _, window, cx| menu.dismiss(window, cx)))
            // A right-click inside the menu must not reach what lies under it.
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            // Clicks on the card must not also reach the row or category lying under it.
            .occlude()
            .flex()
            .flex_col()
            .min_w(length(
                self.placement
                    .minimum_width
                    .map_or(COMPONENT_CONTEXT_MENU_MIN_WIDTH, |width| {
                        width.max(COMPONENT_CONTEXT_MENU_MIN_WIDTH)
                    }),
            ))
            .max_w(length(COMPONENT_CONTEXT_MENU_MAX_WIDTH))
            .map(|card| {
                if is_bubble {
                    card.relative()
                        .p(length(COMPONENT_USER_PANEL_MENU_PADDING))
                        .pt(length(COMPONENT_USER_PANEL_MENU_PADDING_TOP))
                        .rounded(length(COMPONENT_USER_PANEL_MENU_RADIUS))
                } else {
                    card.p(length(COMPONENT_CONTEXT_MENU_PADDING))
                        .rounded(length(COMPONENT_CONTEXT_MENU_RADIUS))
                }
            })
            .border(length(COMPONENT_CONTEXT_MENU_BORDER_WIDTH))
            .border_color(color(tokens.component_context_menu_border))
            .bg(color(tokens.component_context_menu_background))
            .shadow(shadow(tokens.component_context_menu_shadow))
            .children(quick_keys)
            .children(rows);
        // The bubble's tab sits beside the card, not in it: a card paints its border over its
        // children, which would cross the tab.
        let card = div()
            .relative()
            .child(card)
            .children(
                self.bubble_tab
                    .clone()
                    .map(|tab| bubble_tab(tab, window, cx)),
            )
            .with_animation(
                "context-menu-enter",
                Animation::new(Duration::from_millis(MOTION_DURATION_FAST.0))
                    .with_easing(|progress| easing(MOTION_EASING_ENTER).sample(progress)),
                move |card, progress| {
                    // Drops in below its origin, lifts in above it.
                    let travel = drop_distance * (1.0 - progress);
                    card.mt(length(if is_above { travel } else { -travel }))
                        .opacity(progress)
                },
            );

        let margin = px(COMPONENT_CONTEXT_MENU_VIEWPORT_MARGIN);
        let position: Point<Pixels> = point(px(self.placement.left), px(self.placement.top));
        deferred(
            anchored()
                .position(position)
                .snap_to_window_with_margin(margin)
                .child(card),
        )
        .with_priority(if self.is_over_dialogs {
            MENU_PRIORITY_OVER_DIALOGS
        } else {
            1
        })
    }
}

/// Above a modal dialog's layer (priority 2).
const MENU_PRIORITY_OVER_DIALOGS: usize = 3;

/// A row of a plain menu: the status shape leads a choice, the item's icon (or its check) ends
/// it.
fn plain_row(
    row: gpui::Stateful<gpui::Div>,
    item: &MenuItem,
    is_active: bool,
    is_ring_shown: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let (text, fill) = item_colours(item.tone, is_active, theme(cx));
    let choice = item.choice;
    let is_checked = item.is_checked;
    let is_icon_leading = item.value.is_some() || item.is_icon_leading;
    row.relative()
        .flex()
        .items_center()
        .justify_between()
        .gap(length(SPACE_XS))
        .min_h(length(COMPONENT_CONTEXT_MENU_ITEM_HEIGHT))
        .px(length(COMPONENT_CONTEXT_MENU_ITEM_PADDING_INLINE))
        .py(length(SPACE_2XS / 2.0))
        .rounded(length(COMPONENT_CONTEXT_MENU_ITEM_RADIUS))
        .text_color(text)
        .when_some(fill, gpui::Styled::bg)
        .when_some(choice, |row, choice| {
            row.child(
                div()
                    .flex_none()
                    .size(length(COMPONENT_CONTEXT_MENU_ITEM_ICON_SIZE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(StatusIndicator::new(
                        choice.status,
                        COMPONENT_STATUS_SIZE_MENU,
                    )),
            )
        })
        // A row leading to choices (or back): its icon first, its value and a chevron at the end.
        .when(is_icon_leading, |row| {
            row.child(icon(
                item.icon,
                COMPONENT_CONTEXT_MENU_ITEM_ICON_SIZE,
                color(theme(cx).component_context_menu_item_hint_text),
            ))
        })
        .child(div().flex_1().min_w_0().child(item.label.clone()))
        .when_some(item.value.clone(), |row, value| {
            row.child(
                with_type(div(), TYPE_BODY_SM)
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(length(SPACE_3XS))
                    .text_color(color(theme(cx).component_context_menu_item_hint_text))
                    .child(div().min_w_0().child(value))
                    .child(icon(
                        IconName::CaretRight,
                        COMPONENT_VOICE_PANEL_CARET_SIZE,
                        color(theme(cx).component_context_menu_item_hint_text),
                    )),
            )
        })
        // The check says which choice is current without relying on colour.
        .when(
            !is_icon_leading && choice.is_none_or(|choice| choice.is_checked),
            |row| {
                let shown = if is_checked == Some(true) {
                    Some(IconName::Check)
                } else {
                    // A choice not taken keeps the check's place empty, never a check.
                    (item.icon != IconName::Check).then_some(item.icon)
                };
                row.child(
                    div()
                        .flex_none()
                        .size(length(COMPONENT_CONTEXT_MENU_ITEM_ICON_SIZE))
                        .when_some(shown, |slot, shown| {
                            slot.child(icon(shown, COMPONENT_CONTEXT_MENU_ITEM_ICON_SIZE, text))
                        }),
                )
            },
        )
        .when(is_ring_shown, |row| {
            row.child(inset_focus_ring(COMPONENT_CONTEXT_MENU_ITEM_RADIUS, cx))
        })
}

/// A tip or a warning under the item before it, in small muted words.
fn note_row(text: SharedString, is_warning: bool, cx: &App) -> gpui::Div {
    let tokens = theme(cx);
    with_type(div(), TYPE_BODY_SM)
        .flex()
        .gap(length(SPACE_2XS))
        .px(length(COMPONENT_CONTEXT_MENU_ITEM_PADDING_INLINE))
        .pb(length(SPACE_2XS))
        .text_color(color(tokens.component_voice_panel_menu_tip_text))
        .when(is_warning, |note| {
            note.child(div().flex_none().mt(length(SPACE_3XS)).child(icon(
                IconName::WarningCircle,
                COMPONENT_VOICE_PANEL_SIGNAL_ICON_SIZE,
                color(tokens.component_voice_panel_problem_icon),
            )))
        })
        .child(div().flex_1().min_w_0().child(text))
}

/// The share menu's Stop sharing: a soft red pill on its lip across the menu; its label wraps
/// rather than being cut, its side padding kept.
fn stop_pill_row(
    row: gpui::Stateful<gpui::Div>,
    item: &MenuItem,
    is_active: bool,
    is_ring_shown: bool,
    window: &Window,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let tokens = theme(cx);
    let (fill, text) = if is_active {
        (
            tokens.component_voice_panel_stop_background_hover,
            tokens.component_voice_panel_stop_text_hover,
        )
    } else {
        (
            tokens.component_voice_panel_stop_background,
            tokens.component_voice_panel_stop_text,
        )
    };
    let text = color(text);
    let radius = COMPONENT_VOICE_PANEL_STOP_HEIGHT / 2.0;
    with_type(row, TYPE_BUTTON)
        .relative()
        .mt(length(SPACE_2XS))
        .mb(length(COMPONENT_CHAT_HEADER_ROUND_LIP_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .gap(length(SPACE_XS))
        .min_h(length(COMPONENT_VOICE_PANEL_STOP_HEIGHT))
        .px(length(COMPONENT_VOICE_PANEL_PILL_PADDING_INLINE))
        .py(length(COMPONENT_VOICE_PANEL_PILL_PADDING_BLOCK))
        .rounded(length(radius))
        .bg(color(fill))
        .shadow(lip(
            color(tokens.component_voice_panel_stop_lip),
            COMPONENT_CHAT_HEADER_ROUND_LIP_HEIGHT,
            window,
        ))
        .text_color(text)
        .child(icon(item.icon, COMPONENT_VOICE_PANEL_CARET_SIZE, text))
        .child(div().min_w_0().text_center().child(item.label.clone()))
        .when(is_ring_shown, |row| row.child(inset_focus_ring(radius, cx)))
}

/// A solid lip under a raised shape, `height` token pixels tall.
fn lip(colour: Hsla, height: f32, window: &Window) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: colour,
        offset: point(px(0.0), length(height).to_pixels(window.rem_size())),
        blur_radius: px(0.0),
        spread_radius: px(0.0),
        inset: false,
    }]
}

/// A row of the bubble (`UserCard.svelte`'s `menuRowClass`): a pill, its lead in a round, its
/// hint under the label; the current choice takes the apricot wash, the notch and a check in an
/// apricot round.
#[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
fn bubble_row(
    row: gpui::Stateful<gpui::Div>,
    item: &MenuItem,
    is_active: bool,
    is_ring_shown: bool,
    window: &Window,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let tokens = theme(cx);
    let is_current = item.choice.is_some_and(|choice| choice.is_checked);
    let (text, hint) = if is_current || is_active {
        (
            tokens.component_context_menu_item_text_focus,
            tokens.component_context_menu_item_hint_text_focus,
        )
    } else {
        (
            tokens.component_context_menu_item_text,
            tokens.component_context_menu_item_hint_text,
        )
    };
    let fill = if is_current {
        Some(tokens.component_user_panel_menu_row_background_selected)
    } else if is_active {
        Some(tokens.component_user_panel_menu_row_background_hover)
    } else {
        None
    };
    let lead = div()
        .flex_none()
        .size(length(COMPONENT_USER_PANEL_MENU_LEAD_SIZE))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(color(tokens.component_user_panel_menu_lead_background))
        .child(match item.choice {
            Some(choice) => {
                StatusIndicator::new(choice.status, COMPONENT_STATUS_SIZE_MENU).into_any_element()
            }
            None => icon(
                item.icon,
                COMPONENT_USER_PANEL_MENU_LEAD_ICON_SIZE,
                color(text),
            )
            .into_any_element(),
        });
    row.relative()
        .flex()
        .items_center()
        .gap(length(COMPONENT_USER_PANEL_MENU_ROW_GAP))
        .min_h(length(COMPONENT_USER_PANEL_MENU_ROW_MIN_HEIGHT))
        .pl(length(COMPONENT_USER_PANEL_MENU_ROW_PADDING_START))
        .pr(length(COMPONENT_USER_PANEL_MENU_ROW_PADDING_END))
        .py(length(SPACE_2XS))
        .rounded_full()
        .text_color(color(text))
        .when_some(fill, |row, fill| row.bg(color(fill)))
        .when(is_current, |row| {
            row.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(length(-COMPONENT_CHANNEL_ROW_UNREAD_PILL_WIDTH))
                    .w(length(COMPONENT_CHANNEL_ROW_UNREAD_PILL_WIDTH))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .h(length(COMPONENT_CHANNEL_ROW_SELECTED_NOTCH_HEIGHT))
                            .rounded_full()
                            .bg(color(tokens.component_channel_row_selected_notch_color)),
                    ),
            )
        })
        .child(lead)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(item.label.clone())
                .when_some(item.description.clone(), |names, description| {
                    names.child(
                        with_type(div(), TYPE_BODY_SM)
                            .text_color(color(hint))
                            .child(description),
                    )
                }),
        )
        .when(is_current, |row| {
            row.child(
                div()
                    .flex_none()
                    .size(length(COMPONENT_USER_PANEL_MENU_CHECK_SIZE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(color(tokens.component_user_panel_menu_check_background))
                    .shadow(lip(
                        color(tokens.component_user_panel_menu_check_lip),
                        COMPONENT_USER_PANEL_MENU_CHECK_LIP_HEIGHT,
                        window,
                    ))
                    .child(icon(
                        IconName::Check,
                        COMPONENT_USER_PANEL_MENU_CHECK_ICON_SIZE,
                        color(tokens.component_user_panel_menu_check_icon),
                    )),
            )
        })
        .when(is_ring_shown, |row| {
            row.child(inset_focus_ring(
                COMPONENT_USER_PANEL_MENU_ROW_MIN_HEIGHT / 2.0,
                cx,
            ))
        })
}

/// The bubble's dotted rule (`.mw-dot-rule`): small round dots across the row.
fn bubble_rule(cx: &App) -> impl IntoElement {
    let dot = color(theme(cx).component_user_panel_menu_rule);
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            // In token pixels, scaled to the window's text size where painted.
            let scale = token_pixel_scale(window);
            let diameter = COMPONENT_USER_PANEL_MENU_RULE_DOT_SIZE * scale;
            let spacing = COMPONENT_USER_PANEL_MENU_RULE_SPACING * scale;
            let top = bounds.origin.y + (bounds.size.height - px(diameter)) / 2.0;
            let mut x = 0.0;
            while x + diameter <= f32::from(bounds.size.width) {
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(bounds.origin.x + px(x), top),
                            size(px(diameter), px(diameter)),
                        ),
                        dot,
                    )
                    .corner_radii(px(diameter / 2.0)),
                );
                x += spacing;
            }
        },
    )
    .flex_none()
    .mx(length(SPACE_SM))
    .my(length(SPACE_2XS))
    .h(length(COMPONENT_USER_PANEL_MENU_RULE_HEIGHT))
}

/// The tab naming the bubble on its top edge, half above it; drawn only, the menu's own name is
/// what screen readers hear.
fn bubble_tab(tab: SharedString, window: &Window, cx: &App) -> impl IntoElement {
    let tokens = theme(cx);
    let ink = color(tokens.component_user_panel_menu_tab_text);
    with_type(div(), TYPE_BADGE)
        .absolute()
        .left(length(COMPONENT_USER_PANEL_MENU_TAB_INSET))
        .top(length(-COMPONENT_USER_PANEL_MENU_TAB_HEIGHT / 2.0))
        .h(length(COMPONENT_USER_PANEL_MENU_TAB_HEIGHT))
        .pl(length(COMPONENT_USER_PANEL_MENU_TAB_PADDING_START))
        .pr(length(COMPONENT_USER_PANEL_MENU_TAB_PADDING_END))
        .flex()
        .items_center()
        .gap(length(SPACE_XS))
        .whitespace_nowrap()
        .rounded_full()
        .bg(color(tokens.component_user_panel_menu_tab_background))
        .shadow(lip(
            color(tokens.component_user_panel_menu_tab_lip),
            COMPONENT_CHAT_HEADER_ROUND_LIP_HEIGHT,
            window,
        ))
        .text_color(ink)
        .child(
            div()
                .flex_none()
                .size(length(COMPONENT_USER_PANEL_MENU_TAB_DOT_SIZE))
                .rounded_full()
                .bg(ink),
        )
        .child(tab)
}

debug_without_callbacks!(MenuItem, label);
debug_without_callbacks!(MenuKey, glyph);
debug_without_callbacks!(MenuEntry);
debug_without_callbacks!(ContextMenu, label);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_wrap_and_home_end_jump() {
        assert_eq!(next_menu_item_index("down", Some(2), 3), Some(0));
        assert_eq!(next_menu_item_index("up", Some(0), 3), Some(2));
        assert_eq!(next_menu_item_index("up", None, 3), Some(2));
        assert_eq!(next_menu_item_index("down", None, 3), Some(0));
        assert_eq!(next_menu_item_index("home", Some(2), 3), Some(0));
        assert_eq!(next_menu_item_index("end", Some(0), 3), Some(2));
        assert_eq!(next_menu_item_index("left", Some(0), 3), None);
        assert_eq!(next_menu_item_index("down", None, 0), None);
    }

    #[test]
    fn typeahead_ignores_accents_and_cycles_through_shared_letters() {
        let labels: Vec<SharedString> = ["Copier", "Épingler", "Éditer", "Supprimer"]
            .into_iter()
            .map(SharedString::from)
            .collect();
        assert_eq!(typeahead_menu_item_index("e", None, &labels), Some(1));
        assert_eq!(typeahead_menu_item_index("e", Some(1), &labels), Some(2));
        assert_eq!(typeahead_menu_item_index("E", Some(2), &labels), Some(1));
        assert_eq!(typeahead_menu_item_index("s", Some(0), &labels), Some(3));
        assert_eq!(typeahead_menu_item_index("x", None, &labels), None);
        assert_eq!(typeahead_menu_item_index(" ", None, &labels), None);
        assert_eq!(typeahead_menu_item_index("ab", None, &labels), None);
    }

    #[test]
    fn a_pointer_menu_opens_down_and_right_and_flips_at_the_window_edges() {
        let menu = (200.0, 100.0);
        let viewport = (800.0, 600.0);
        let below = place_menu(
            MenuOrigin::Point { x: 100.0, y: 100.0 },
            menu,
            viewport,
            0.0,
            4.0,
        );
        assert_eq!(
            (below.left, below.top, below.is_above),
            (100.0, 100.0, false)
        );
        let corner = place_menu(
            MenuOrigin::Point { x: 780.0, y: 580.0 },
            menu,
            viewport,
            0.0,
            4.0,
        );
        assert_eq!(
            (corner.left, corner.top, corner.is_above),
            (580.0, 480.0, true)
        );
    }

    #[test]
    fn an_anchored_menu_goes_below_or_above_and_stretches_to_its_opener() {
        let button = MenuAnchor {
            top: 500.0,
            bottom: 540.0,
            left: 10.0,
            right: 250.0,
        };
        let above = place_menu(
            MenuOrigin::Anchor {
                bounds: button,
                alignment: MenuAlignment::Stretch,
            },
            (188.0, 100.0),
            (800.0, 600.0),
            8.0,
            4.0,
        );
        assert_eq!(above.top, 392.0);
        assert!(above.is_above);
        assert_eq!(above.minimum_width, Some(240.0));
        let end = place_menu(
            MenuOrigin::Anchor {
                bounds: MenuAnchor {
                    top: 10.0,
                    bottom: 50.0,
                    left: 100.0,
                    right: 300.0,
                },
                alignment: MenuAlignment::End,
            },
            (188.0, 100.0),
            (800.0, 600.0),
            0.0,
            4.0,
        );
        assert_eq!((end.top, end.left, end.is_above), (50.0, 112.0, false));
    }

    #[test]
    fn a_popover_lines_up_with_the_buttons_right_edge_inside_the_window() {
        let button = MenuAnchor {
            top: 100.0,
            bottom: 140.0,
            left: 50.0,
            right: 80.0,
        };
        assert_eq!(
            popover_position_beside_anchor(button, (300.0, 200.0), (800.0, 600.0), 8.0),
            (148.0, 0.0)
        );
    }

    #[test]
    fn menus_and_popovers_stay_inside_the_window_content_under_the_title_band() {
        // A floating window's content: 13 px of frame on the sides, a 32 px band on top.
        let content = PlacementArea {
            left: 13.0,
            top: 45.0,
            width: 774.0,
            height: 542.0,
        };
        let near_the_top = place_menu_in_area(
            MenuOrigin::Point { x: 790.0, y: 20.0 },
            (188.0, 100.0),
            content,
            0.0,
            4.0,
        );
        assert_eq!((near_the_top.top, near_the_top.left), (49.0, 595.0));
        let button = MenuAnchor {
            top: 100.0,
            bottom: 140.0,
            left: 50.0,
            right: 80.0,
        };
        assert_eq!(
            popover_position_beside_anchor_in_area(button, (300.0, 200.0), content, 8.0),
            (148.0, 13.0),
            "never in the frame's margin"
        );
    }

    #[test]
    fn the_estimated_height_counts_rows_separators_and_padding() {
        let noop = MenuItem::new("A", IconName::Copy, |_, _| {});
        let entries = vec![
            MenuEntry::Item(noop.clone()),
            MenuEntry::Separator,
            MenuEntry::Item(noop),
        ];
        assert!((estimated_menu_height(&[], &entries) - (32.0 * 2.0 + 9.0 + 14.0)).abs() < 1e-4);
        let key = MenuKey {
            glyph: "👍".into(),
            label: "React with 👍".into(),
            is_checked: false,
            on_select: Arc::new(|_, _| {}),
        };
        assert!(
            (estimated_menu_height(&[key], &entries) - (40.0 + 32.0 * 2.0 + 9.0 + 14.0)).abs()
                < 1e-4,
            "the row of keys: a 32 px key and `space.2xs` above and below"
        );
    }
}
