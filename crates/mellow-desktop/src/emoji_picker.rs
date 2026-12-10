//! `EmojiPicker.svelte` and `recent-emoji.svelte.ts` (DESIGN.md §6.52): search first, then a bar
//! of categories, then the recently used, the open server's own emoji (§6.58) and the built-in
//! set by category. One Tab stop each for the search, the bar and the emoji; arrows move within
//! them, Page Up and Page Down jump between categories, Enter picks, Esc closes. A light-dismiss
//! popover beside the button that opened it, kept inside the window. The search is a sunken pill
//! on a dotted rule, the categories a pill rail whose open tab springs from place to place, and a
//! strip at the foot shows the emoji pointed at (or the keyboard's) with its name and `:code:`.
//!
//! The rows are a virtual list, so opening it draws only what shows. The host owns the entity
//! while it is open, renders it anywhere (it draws itself above everything) and decides what a
//! pick does and where focus goes; the picker never moves focus out of itself.
//!
//! shortcut: section headings scroll with their rows instead of sticking to the top, and the
//! phone sheet form is left out (the desktop has no coarse pointer layout); revisit if the
//! picker gets a GIF tab beside it.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Bounds, BoxShadow, Context,
    ElementId, Entity, EventEmitter, FocusHandle, Focusable, Hsla, InteractiveElement as _,
    IntoElement, KeyBinding, KeyDownEvent, ListAlignment, ListOffset, ListState, ObjectFit,
    ParentElement as _, Pixels, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledImage as _, Subscription, Task, Window, actions, anchored, canvas, deferred,
    div, fill, img, point, prelude::FluentBuilder as _, px, relative, size,
};
use gpui_base::motion::{Spring, spring};
use gpui_component::input::{Input, InputEvent, InputState};
use mellow_client_core::DownloadableFile;
use mellow_client_core::shared_logic::emoji_catalogue::{EMOJI_CATALOGUE, EmojiCategory};
use mellow_client_core::shared_logic::emoji_picker::{
    EmojiGridKeyPress, EmojiGridMove, PickerEmoji, PickerSection, PickerSectionKind,
    next_emoji_cell, picker_sections,
};
use mellow_protocol::{CustomEmoji, Snowflake};

use crate::components::{
    FocusNextControl, FocusPreviousControl, LiveRegion as _, MenuAnchor, PlacementArea, Tooltip,
    bullet_heading, colour_transition, easing, focus_next_inside, focus_previous_inside, icon,
    inset_focus_ring, popover_position_beside_anchor_in_area, shadow, with_type,
};
use crate::i18n::{Strings, strings};
use crate::messages::{picture_animation, picture_for_box};
use crate::preferences::{change_preferences, preferences};
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_CONTEXT_MENU_ITEM_ICON_SIZE, COMPONENT_CONTEXT_MENU_VIEWPORT_MARGIN,
    COMPONENT_EMOJI_PICKER_BORDER_WIDTH, COMPONENT_EMOJI_PICKER_CATEGORY_ICON_SIZE,
    COMPONENT_EMOJI_PICKER_CATEGORY_INSET, COMPONENT_EMOJI_PICKER_CATEGORY_RADIUS,
    COMPONENT_EMOJI_PICKER_CATEGORY_SIZE, COMPONENT_EMOJI_PICKER_CELL_HOVER_RADIUS,
    COMPONENT_EMOJI_PICKER_CELL_SIZE, COMPONENT_EMOJI_PICKER_EMOJI_SIZE,
    COMPONENT_EMOJI_PICKER_GAP, COMPONENT_EMOJI_PICKER_HEIGHT, COMPONENT_EMOJI_PICKER_LIP_HEIGHT,
    COMPONENT_EMOJI_PICKER_PADDING, COMPONENT_EMOJI_PICKER_PREVIEW_EMOJI_SIZE,
    COMPONENT_EMOJI_PICKER_PREVIEW_GAP, COMPONENT_EMOJI_PICKER_PREVIEW_MIN_HEIGHT,
    COMPONENT_EMOJI_PICKER_PREVIEW_PADDING_BLOCK, COMPONENT_EMOJI_PICKER_PREVIEW_PADDING_INLINE,
    COMPONENT_EMOJI_PICKER_PREVIEW_RADIUS, COMPONENT_EMOJI_PICKER_RADIUS,
    COMPONENT_EMOJI_PICKER_RAIL_PADDING, COMPONENT_EMOJI_PICKER_RAIL_RADIUS,
    COMPONENT_EMOJI_PICKER_SEARCH_PADDING_INLINE, COMPONENT_EMOJI_PICKER_SEARCH_PILL_HEIGHT,
    COMPONENT_EMOJI_PICKER_SEARCH_RADIUS, COMPONENT_EMOJI_PICKER_SEARCH_RULE_DOT_SIZE,
    COMPONENT_EMOJI_PICKER_SEARCH_RULE_OFFSET, COMPONENT_EMOJI_PICKER_SEARCH_RULE_SPACING,
    COMPONENT_EMOJI_PICKER_SEARCH_SHADE_DEPTH, COMPONENT_EMOJI_PICKER_WIDTH, MOTION_DURATION_FAST,
    MOTION_DURATION_SPRING, MOTION_EASING_ENTER, MOTION_SPRING_SETTLE_DAMPING_RATIO, SPACE_2XS,
    SPACE_XS, TYPE_BODY, TYPE_BODY_SM,
};
use crate::theme::{animation_duration, color, length, theme};

/// Popovers draw at menus' priority; modal dialogs' scrims draw at 2.
const POPOVER_DRAW_PRIORITY: usize = 1;
const OVER_DIALOGS_DRAW_PRIORITY: usize = 3;

/// Cells in a row: as many as the panel's inside holds (the web's `auto-fill` grid).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Positive, far below `usize::MAX`.
pub const EMOJI_PICKER_COLUMNS: usize = ((COMPONENT_EMOJI_PICKER_WIDTH
    - 2.0 * (COMPONENT_EMOJI_PICKER_PADDING + COMPONENT_EMOJI_PICKER_BORDER_WIDTH))
    / COMPONENT_EMOJI_PICKER_CELL_SIZE) as usize;
/// Each cell's share of a row.
#[allow(clippy::cast_precision_loss)] // A handful of columns.
const CELL_WIDTH_SHARE: f32 = 1.0 / EMOJI_PICKER_COLUMNS as f32;
/// Rows drawn beyond the visible part, so scrolling does not pop in.
const LIST_OVERDRAW: f32 = COMPONENT_EMOJI_PICKER_HEIGHT;
const KEY_CONTEXT: &str = "EmojiPicker";

actions!(
    mellow_emoji_picker,
    [
        /// Down in the search field: into the emoji.
        DownInEmojiSearch,
        /// Esc anywhere in the picker: it closes.
        CloseEmojiPicker
    ]
);

/// Binds the picker's keys over the search field's own; call once at start, after
/// `gpui_component::init`, so these win over the field's bindings for the same keys.
pub fn bind_emoji_picker_keys(cx: &mut App) {
    let search = Some("EmojiPicker > Input");
    cx.bind_keys([
        KeyBinding::new("down", DownInEmojiSearch, search),
        KeyBinding::new("escape", CloseEmojiPicker, search),
        KeyBinding::new("tab", FocusNextControl, search),
        KeyBinding::new("shift-tab", FocusPreviousControl, search),
        KeyBinding::new("escape", CloseEmojiPicker, Some(KEY_CONTEXT)),
    ]);
}

/// The open server's own emoji, offered after the recent ones and titled with its name; the host
/// passes none in a conversation, where custom emoji are not offered (ADR-0028).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiPickerServer {
    pub name: SharedString,
    pub emojis: Vec<CustomEmoji>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmojiPickerEvent {
    Picked(PickerEmoji),
    /// Esc (focus belongs back where the picker came from) or a click outside (focus stays
    /// where the click put it).
    Dismissed {
        should_return_focus: bool,
    },
}

/// One line of the virtual list: a section's heading, or a row of its cells (indices over all
/// sections).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PickerLine {
    Heading(usize),
    Cells {
        section: usize,
        start: usize,
        end: usize,
    },
}

impl PickerLine {
    fn section(self) -> usize {
        match self {
            Self::Heading(section) | Self::Cells { section, .. } => section,
        }
    }
}

/// The sections laid out in lines of `columns` cells, with each section's first cell and line.
fn lay_out(
    sections: &[PickerSection],
    columns: usize,
) -> (Vec<PickerLine>, Vec<usize>, Vec<usize>) {
    let mut lines = Vec::new();
    let mut section_starts = Vec::with_capacity(sections.len());
    let mut heading_lines = Vec::with_capacity(sections.len());
    let mut start = 0;
    for (section, contents) in sections.iter().enumerate() {
        section_starts.push(start);
        heading_lines.push(lines.len());
        lines.push(PickerLine::Heading(section));
        for row in contents.emoji.chunks(columns.max(1)) {
            lines.push(PickerLine::Cells {
                section,
                start,
                end: start + row.len(),
            });
            start += row.len();
        }
    }
    (lines, section_starts, heading_lines)
}

pub struct EmojiPicker {
    search: Entity<InputState>,
    recent: Vec<String>,
    server: Option<EmojiPickerServer>,
    sections: Vec<PickerSection>,
    lines: Vec<PickerLine>,
    section_starts: Vec<usize>,
    heading_lines: Vec<usize>,
    list: ListState,
    /// The emoji's one Tab stop.
    active_index: usize,
    /// The category the list shows, lit in the bar.
    current_section: usize,
    /// The category keyboard focus is on in the bar.
    highlighted_category: usize,
    hovered_index: Option<usize>,
    focus_handle: FocusHandle,
    bar_focus: FocusHandle,
    grid_focus: FocusHandle,
    position: gpui::Point<Pixels>,
    /// Drawn above menus, or above modal dialogs for a picker inside one.
    draw_priority: usize,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<EmojiPickerEvent> for EmojiPicker {}

impl Focusable for EmojiPicker {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EmojiPicker {
    /// Opens beside `anchor` (the button that opened it: right edges lined up, below when the
    /// window has room, else above) with the search field focused. `recent` are the account's
    /// recently used emoji, latest first.
    pub fn open(
        anchor: Bounds<Pixels>,
        recent: Vec<String>,
        server: Option<EmojiPickerServer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let catalogue = strings(cx);
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(catalogue.emoji_picker().placeholder())
        });
        let subscriptions = vec![cx.subscribe_in(
            &search,
            window,
            |picker, _, event: &InputEvent, _, cx| match event {
                InputEvent::Change => picker.follow_query(cx),
                InputEvent::PressEnter { .. } => picker.pick(0, cx),
                _ => {}
            },
        )];
        search.update(cx, |search, cx| search.focus(window, cx));

        let rem_size = window.rem_size();
        let in_window = |pixels: f32| f32::from(length(pixels).to_pixels(rem_size));
        let (top, left) = popover_position_beside_anchor_in_area(
            MenuAnchor {
                top: f32::from(anchor.top()),
                bottom: f32::from(anchor.bottom()),
                left: f32::from(anchor.left()),
                right: f32::from(anchor.right()),
            },
            (
                in_window(COMPONENT_EMOJI_PICKER_WIDTH),
                in_window(COMPONENT_EMOJI_PICKER_HEIGHT),
            ),
            PlacementArea::of_window_content(window, 1.0),
            in_window(COMPONENT_EMOJI_PICKER_GAP),
        );

        let list = ListState::new(0, ListAlignment::Top, px(LIST_OVERDRAW));
        let picker = cx.entity().downgrade();
        list.set_scroll_handler(move |event, window, cx| {
            let was_end_shown = event.visible_range.end;
            let _ = picker.update(cx, |_, cx| {
                // The list is borrowed while it calls this, and the event's range predates the
                // move: read the new scroll top once it is done.
                cx.defer_in(window, move |picker, window, cx| {
                    picker.follow_scroll(was_end_shown, window, cx);
                });
            });
        });
        let mut picker = Self {
            search,
            recent,
            server,
            sections: Vec::new(),
            lines: Vec::new(),
            section_starts: Vec::new(),
            heading_lines: Vec::new(),
            list,
            active_index: 0,
            current_section: 0,
            highlighted_category: 0,
            hovered_index: None,
            focus_handle: cx.focus_handle(),
            bar_focus: cx.focus_handle().tab_stop(true),
            grid_focus: cx.focus_handle().tab_stop(true),
            position: point(px(left), px(top)),
            draw_priority: POPOVER_DRAW_PRIORITY,
            _subscriptions: subscriptions,
        };
        picker.rebuild_sections("");
        picker
    }

    /// A picker opened from inside a modal dialog draws above the dialog's scrim.
    #[must_use]
    pub fn over_dialogs(mut self) -> Self {
        self.draw_priority = OVER_DIALOGS_DRAW_PRIORITY;
        self
    }

    fn rebuild_sections(&mut self, query: &str) {
        let server_emojis = self.server.as_ref().map(|server| server.emojis.as_slice());
        self.sections = picker_sections(query, &self.recent, server_emojis);
        let (lines, section_starts, heading_lines) = lay_out(&self.sections, EMOJI_PICKER_COLUMNS);
        self.list.reset(lines.len());
        self.lines = lines;
        self.section_starts = section_starts;
        self.heading_lines = heading_lines;
        self.active_index = 0;
        self.current_section = 0;
        self.highlighted_category = 0;
        self.hovered_index = None;
    }

    fn follow_query(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value().to_string();
        self.rebuild_sections(&query);
        cx.notify();
    }

    fn is_browsing(&self, cx: &App) -> bool {
        self.search.read(cx).value().trim().is_empty()
    }

    fn emoji_count(&self) -> usize {
        self.sections
            .iter()
            .map(|section| section.emoji.len())
            .sum()
    }

    fn emoji_at(&self, index: usize) -> Option<&PickerEmoji> {
        let section = self
            .section_starts
            .iter()
            .rposition(|&start| start <= index)?;
        self.sections[section]
            .emoji
            .get(index - self.section_starts[section])
    }

    fn pick(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(emoji) = self.emoji_at(index).cloned() {
            cx.emit(EmojiPickerEvent::Picked(emoji));
        }
    }

    /// The bar follows the list: the section of the first line shown, or the last one once the
    /// list is scrolled to its end (a short last section never reaches the top).
    fn follow_scroll(
        &mut self,
        visible_end_before: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let is_at_end =
            self.list.is_scrolled_to_end() == Some(true) || visible_end_before >= self.lines.len();
        let line = if is_at_end {
            self.lines.len().checked_sub(1)
        } else {
            Some(self.list.logical_scroll_top().item_ix)
        };
        if let Some(section) = line
            .and_then(|line| self.lines.get(line))
            .map(|line| line.section())
        {
            self.show_current_section(section, window, cx);
        }
    }

    fn show_current_section(&mut self, section: usize, window: &Window, cx: &mut Context<Self>) {
        if section != self.current_section {
            self.current_section = section;
            // The bar's keyboard place follows too, unless the reader is moving through it.
            if !self.bar_focus.is_focused(window) {
                self.highlighted_category = section;
            }
            cx.notify();
        }
    }

    /// A category from the bar: the list scrolls to it, and the emoji's Tab stop moves to its
    /// first.
    fn show_section(&mut self, section: usize, cx: &mut Context<Self>) {
        let Some(&line) = self.heading_lines.get(section) else {
            return;
        };
        self.list.scroll_to(ListOffset {
            item_ix: line,
            offset_in_item: px(0.0),
        });
        self.current_section = section;
        self.highlighted_category = section;
        self.active_index = self.section_starts[section];
        cx.notify();
    }

    fn line_of_cell(&self, index: usize) -> Option<usize> {
        let section = self
            .section_starts
            .iter()
            .rposition(|&start| start <= index)?;
        let row = (index - self.section_starts[section]) / EMOJI_PICKER_COLUMNS;
        Some(self.heading_lines[section] + 1 + row)
    }

    fn focus_cell(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.active_index = index;
        if let Some(line) = self.line_of_cell(index) {
            // Its heading too when it opens a section, so the reader sees where they are.
            let is_first_row =
                index - self.section_starts[self.lines[line].section()] < EMOJI_PICKER_COLUMNS;
            self.list
                .scroll_to_reveal_item(if is_first_row { line - 1 } else { line });
            self.list.scroll_to_reveal_item(line);
            // Revealing does not call the scroll handler: the bar follows the active cell.
            self.show_current_section(self.lines[line].section(), window, cx);
        }
        window.focus(&self.grid_focus, cx);
        cx.notify();
    }

    fn down_in_search(
        &mut self,
        _: &DownInEmojiSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.emoji_count() > 0 {
            self.focus_cell(0, window, cx);
        }
    }

    fn on_grid_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        if modifiers.alt || modifiers.shift {
            return;
        }
        let is_control_held = if cfg!(target_os = "macos") {
            modifiers.platform
        } else {
            modifiers.control
        };
        if matches!(keystroke.key.as_str(), "enter" | "space") && !modifiers.modified() {
            cx.stop_propagation();
            self.pick(self.active_index, cx);
            return;
        }
        let section_lengths: Vec<usize> = self
            .sections
            .iter()
            .map(|section| section.emoji.len())
            .collect();
        let Some(next) = next_emoji_cell(
            &section_lengths,
            EMOJI_PICKER_COLUMNS,
            self.active_index,
            EmojiGridKeyPress {
                key: &keystroke.key,
                is_control_held,
            },
        ) else {
            return;
        };
        cx.stop_propagation();
        match next {
            EmojiGridMove::Search => {
                self.search
                    .update(cx, |search, cx| search.focus(window, cx));
            }
            EmojiGridMove::Cell(index) => {
                self.focus_cell(index, window, cx);
                // A new category: its heading goes to the top, as a click in the bar does.
                if matches!(keystroke.key.as_str(), "pageup" | "pagedown")
                    && let Some(section) =
                        self.section_starts.iter().position(|&start| start == index)
                {
                    self.show_section(section, cx);
                }
            }
        }
    }

    /// Arrows between categories (wrapping), Home and End; Enter or Space shows one.
    fn on_bar_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.modified() {
            return;
        }
        let last = self.sections.len().saturating_sub(1);
        let current = self.highlighted_category.min(last);
        let next = match keystroke.key.as_str() {
            "right" => Some(if current == last { 0 } else { current + 1 }),
            "left" => Some(if current == 0 { last } else { current - 1 }),
            "home" => Some(0),
            "end" => Some(last),
            "enter" | "space" => {
                cx.stop_propagation();
                self.show_section(current, cx);
                return;
            }
            _ => None,
        };
        if let Some(next) = next {
            cx.stop_propagation();
            self.highlighted_category = next;
            cx.notify();
        }
    }

    fn section_title(&self, section: &PickerSection, catalogue: Strings) -> SharedString {
        let words = catalogue.emoji_picker();
        let categories = words.categories();
        match section.kind {
            PickerSectionKind::Results => words.results().into(),
            PickerSectionKind::Recent => words.recent().into(),
            PickerSectionKind::Server => self
                .server
                .as_ref()
                .map(|server| server.name.clone())
                .unwrap_or_default(),
            PickerSectionKind::Category(category) => match category {
                EmojiCategory::People => categories.people(),
                EmojiCategory::Nature => categories.nature(),
                EmojiCategory::Food => categories.food(),
                EmojiCategory::Activities => categories.activities(),
                EmojiCategory::Travel => categories.travel(),
                EmojiCategory::Objects => categories.objects(),
                EmojiCategory::Symbols => categories.symbols(),
                EmojiCategory::Flags => categories.flags(),
            }
            .into(),
        }
    }

    fn render_line(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        match self.lines.get(index).copied() {
            Some(PickerLine::Heading(section)) => {
                // Whole, wrapping if a server's name is long: never cut.
                let title = self.section_title(&self.sections[section], strings(cx));
                bullet_heading(title, cx)
                    .id(ElementId::named_usize("emoji-heading", section))
                    .role(Role::Heading)
                    .aria_level(3)
                    .w_full()
                    .px(length(SPACE_2XS))
                    .py(length(SPACE_2XS))
                    .text_color(color(tokens.component_emoji_picker_heading_text))
                    .into_any_element()
            }
            Some(PickerLine::Cells { start, end, .. }) => div()
                .w_full()
                .flex()
                .children((start..end).map(|cell| self.render_cell(cell, window, cx)))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }

    fn render_cell(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tokens = theme(cx);
        let Some(emoji) = self.emoji_at(index) else {
            return div().into_any_element();
        };
        let is_grid_focused = self.grid_focus.is_focused(window);
        let is_active = index == self.active_index;
        let is_lit = self.hovered_index == Some(index) || (is_active && is_grid_focused);
        let (label, picture): (SharedString, AnyElement) = match emoji {
            PickerEmoji::Unicode(emoji) => (
                emoji.clone().into(),
                div()
                    .text_size(length(COMPONENT_EMOJI_PICKER_EMOJI_SIZE))
                    .line_height(length(COMPONENT_EMOJI_PICKER_EMOJI_SIZE))
                    .child(emoji.clone())
                    .into_any_element(),
            ),
            PickerEmoji::Custom(custom) => (
                format!(":{}:", custom.name).into(),
                custom_emoji_picture(custom.id, COMPONENT_EMOJI_PICKER_EMOJI_SIZE, window, cx),
            ),
        };
        let tooltip = matches!(emoji, PickerEmoji::Custom(_)).then(|| label.clone());
        // The emoji pointed at or focused sits on a round with its lip (GPUI cannot grow it as the
        // web does).
        let round = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(length(COMPONENT_EMOJI_PICKER_CELL_SIZE))
            .rounded(length(COMPONENT_EMOJI_PICKER_CELL_HOVER_RADIUS))
            .when(is_lit, |round| {
                round
                    .bg(color(tokens.component_emoji_picker_cell_background_hover))
                    .shadow(lip(color(tokens.component_emoji_picker_cell_hover_lip)))
            })
            .child(picture)
            .when(
                is_active && is_grid_focused && window.last_input_was_keyboard(),
                |round| {
                    round.child(inset_focus_ring(
                        COMPONENT_EMOJI_PICKER_CELL_HOVER_RADIUS,
                        cx,
                    ))
                },
            );
        div()
            .id(ElementId::named_usize("emoji-cell", index))
            .role(Role::Button)
            .aria_label(label)
            .when(is_active && is_grid_focused, |cell| {
                cell.aria_active_descendant()
            })
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(relative(CELL_WIDTH_SHARE))
            .h(length(COMPONENT_EMOJI_PICKER_CELL_SIZE))
            .cursor_pointer()
            .when_some(tooltip, |cell, tooltip| {
                cell.tooltip(move |_, cx| Tooltip::view(tooltip.clone(), cx))
                    .tooltip_show_delay(Tooltip::show_delay())
            })
            .on_hover(cx.listener(move |picker, is_hovered: &bool, _, cx| {
                picker.hovered_index = if *is_hovered {
                    Some(index)
                } else {
                    picker.hovered_index.filter(|hovered| *hovered != index)
                };
                cx.notify();
            }))
            .on_click(cx.listener(move |picker, _, _, cx| picker.pick(index, cx)))
            .child(round)
            .into_any_element()
    }

    fn render_category_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let is_bar_focused = self.bar_focus.is_focused(window);
        let is_ring_shown = is_bar_focused && window.last_input_was_keyboard();
        let buttons: Vec<AnyElement> = self
            .sections
            .iter()
            .enumerate()
            .map(|(index, section)| {
                let title = self.section_title(section, catalogue);
                let is_current = index == self.current_section;
                let is_highlighted = is_bar_focused && index == self.highlighted_category;
                let id = ElementId::named_usize("emoji-category", index);
                let tint = colour_transition(
                    ElementId::named_usize("emoji-category-tint", index),
                    color(if is_current {
                        tokens.component_emoji_picker_category_icon_current
                    } else {
                        tokens.component_emoji_picker_category_icon
                    }),
                    window,
                    cx,
                );
                // The server's own emoji: its first one stands for them, as its picture is all
                // they share.
                let symbol = match (section.kind, section.emoji.first()) {
                    (PickerSectionKind::Server, Some(PickerEmoji::Custom(first))) => {
                        custom_emoji_picture(
                            first.id,
                            COMPONENT_EMOJI_PICKER_CATEGORY_ICON_SIZE,
                            window,
                            cx,
                        )
                    }
                    (kind, _) => icon(
                        category_icon(kind),
                        COMPONENT_EMOJI_PICKER_CATEGORY_ICON_SIZE,
                        tint,
                    )
                    .into_any_element(),
                };
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(title.clone())
                    .aria_selected(is_current)
                    .when(
                        is_highlighted,
                        gpui::StatefulInteractiveElement::aria_active_descendant,
                    )
                    .relative()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .justify_center()
                    .h(length(COMPONENT_EMOJI_PICKER_CATEGORY_SIZE))
                    .rounded(length(COMPONENT_EMOJI_PICKER_CATEGORY_RADIUS))
                    .cursor_pointer()
                    .tooltip(move |_, cx| Tooltip::view(title.clone(), cx))
                    .tooltip_show_delay(Tooltip::show_delay())
                    .on_click(cx.listener(move |picker, _, _, cx| picker.show_section(index, cx)))
                    .child(symbol)
                    .when(is_highlighted && is_ring_shown, |button| {
                        button.child(inset_focus_ring(COMPONENT_EMOJI_PICKER_CATEGORY_RADIUS, cx))
                    })
                    .into_any_element()
            })
            .collect();
        let thumb = self.render_category_thumb(window, cx);
        div()
            .id("emoji-categories")
            .role(Role::Toolbar)
            .aria_label(catalogue.emoji_picker().category_bar())
            .track_focus(&self.bar_focus)
            .on_key_down(cx.listener(Self::on_bar_key_down))
            .flex_none()
            .p(length(COMPONENT_EMOJI_PICKER_RAIL_PADDING))
            .rounded(length(COMPONENT_EMOJI_PICKER_RAIL_RADIUS))
            .bg(color(tokens.component_emoji_picker_rail_background))
            .child(
                div()
                    .relative()
                    .flex()
                    .w_full()
                    .child(thumb)
                    .children(buttons),
            )
            .into_any_element()
    }

    /// The open tab is one apricot button on its lip that springs from tab to tab: the tabs share
    /// the rail equally, so its place is a share of the rail's width.
    fn render_category_thumb(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let tokens = theme(cx);
        #[allow(clippy::cast_precision_loss)] // A dozen sections at most.
        let tab_count = self.sections.len().max(1) as f32;
        #[allow(clippy::cast_precision_loss)]
        let place = spring(
            ElementId::Name("emoji-category-thumb".into()),
            self.current_section as f32,
            Spring::new(animation_duration(MOTION_DURATION_SPRING, cx))
                .with_damping(MOTION_SPRING_SETTLE_DAMPING_RATIO),
            window,
            cx,
        );
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(relative(place / tab_count))
            .w(relative(1.0 / tab_count))
            .px(length(COMPONENT_EMOJI_PICKER_CATEGORY_INSET))
            .child(
                div()
                    .size_full()
                    .rounded(length(COMPONENT_EMOJI_PICKER_CATEGORY_RADIUS))
                    .bg(color(
                        tokens.component_emoji_picker_category_background_current,
                    ))
                    .shadow(lip(color(tokens.component_emoji_picker_category_lip))),
            )
    }

    /// The strip at the foot: the emoji pointed at, else the keyboard's (the first of the grid
    /// until it moves), large, with its whole name and `:code:`. The cells already name
    /// themselves to screen readers.
    fn render_preview(&self, window: &Window, cx: &App) -> Option<AnyElement> {
        let tokens = theme(cx);
        let emoji = self.emoji_at(self.hovered_index.unwrap_or(self.active_index))?;
        let picture = match emoji {
            PickerEmoji::Unicode(emoji) => div()
                .text_size(length(COMPONENT_EMOJI_PICKER_PREVIEW_EMOJI_SIZE))
                .line_height(length(COMPONENT_EMOJI_PICKER_PREVIEW_EMOJI_SIZE))
                .child(emoji.clone())
                .into_any_element(),
            PickerEmoji::Custom(custom) => custom_emoji_picture(
                custom.id,
                COMPONENT_EMOJI_PICKER_PREVIEW_EMOJI_SIZE,
                window,
                cx,
            ),
        };
        let words = emoji_preview(emoji).map(|preview| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    with_type(div(), TYPE_BODY)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(color(tokens.component_emoji_picker_preview_name_text))
                        .child(preview.name),
                )
                .child(
                    with_type(div(), TYPE_BODY_SM)
                        .text_color(color(tokens.component_emoji_picker_preview_code_text))
                        .child(format!(":{}:", preview.shortcode)),
                )
        });
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(length(COMPONENT_EMOJI_PICKER_PREVIEW_GAP))
                .min_h(length(COMPONENT_EMOJI_PICKER_PREVIEW_MIN_HEIGHT))
                .px(length(COMPONENT_EMOJI_PICKER_PREVIEW_PADDING_INLINE))
                .py(length(COMPONENT_EMOJI_PICKER_PREVIEW_PADDING_BLOCK))
                .rounded(length(COMPONENT_EMOJI_PICKER_PREVIEW_RADIUS))
                .bg(color(tokens.component_emoji_picker_preview_background))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(length(COMPONENT_EMOJI_PICKER_PREVIEW_EMOJI_SIZE))
                        .child(picture),
                )
                .children(words)
                .into_any_element(),
        )
    }
}

/// What the preview strip says about an emoji.
#[derive(Debug, Clone, PartialEq, Eq)]
struct EmojiPreview {
    name: String,
    shortcode: String,
}

/// A shortcode read aloud: underscores as spaces, the first letter capital (`thumbs_up` →
/// "Thumbs up").
fn readable_shortcode(shortcode: &str) -> String {
    let words = shortcode.replace('_', " ");
    let words = words.trim();
    let mut characters = words.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

/// A built-in emoji by its catalogue shortcode (none outside the catalogue), a server's own by
/// its name. shortcut: the catalogue holds no proper names, so the name is the readable
/// shortcode; show Unicode's names once the catalogue carries them in both languages.
fn emoji_preview(emoji: &PickerEmoji) -> Option<EmojiPreview> {
    let shortcode = match emoji {
        PickerEmoji::Unicode(emoji) => EMOJI_CATALOGUE
            .iter()
            .find(|entry| entry.emoji == emoji)?
            .shortcode
            .clone(),
        PickerEmoji::Custom(custom) => custom.name.clone(),
    };
    Some(EmojiPreview {
        name: readable_shortcode(&shortcode),
        shortcode,
    })
}

/// The solid lip under the open category and the emoji pointed at: a shadow without blur.
fn lip(colour: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: colour,
        offset: point(px(0.0), px(COMPONENT_EMOJI_PICKER_LIP_HEIGHT)),
        blur_radius: px(0.0),
        spread_radius: px(0.0),
        inset: false,
    }]
}

/// The quiet dotted rule the search text is written on.
fn dotted_rule(colour: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let diameter = COMPONENT_EMOJI_PICKER_SEARCH_RULE_DOT_SIZE;
            let mut x = 0.0;
            while x + diameter <= f32::from(bounds.size.width) {
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(bounds.origin.x + px(x), bounds.origin.y),
                            size(px(diameter), px(diameter)),
                        ),
                        colour,
                    )
                    .corner_radii(px(diameter / 2.0)),
                );
                x += COMPONENT_EMOJI_PICKER_SEARCH_RULE_SPACING;
            }
        },
    )
    .absolute()
    .left_0()
    .right_0()
    .bottom(length(COMPONENT_EMOJI_PICKER_SEARCH_RULE_OFFSET))
    .h(length(COMPONENT_EMOJI_PICKER_SEARCH_RULE_DOT_SIZE))
}

/// `CATEGORY_ICONS`; results and the server's emoji (without a picture) take the magnifier.
fn category_icon(kind: PickerSectionKind) -> IconName {
    match kind {
        PickerSectionKind::Results | PickerSectionKind::Server => IconName::MagnifyingGlass,
        PickerSectionKind::Recent => IconName::Clock,
        PickerSectionKind::Category(category) => match category {
            EmojiCategory::People => IconName::Smiley,
            EmojiCategory::Nature => IconName::PawPrint,
            EmojiCategory::Food => IconName::BowlFood,
            EmojiCategory::Activities => IconName::SoccerBall,
            EmojiCategory::Travel => IconName::AirplaneTilt,
            EmojiCategory::Objects => IconName::Lightbulb,
            EmojiCategory::Symbols => IconName::Heart,
            EmojiCategory::Flags => IconName::Flag,
        },
    }
}

/// A server emoji's picture at `size`, still under reduced motion (`CustomEmojiImage.svelte`).
pub(crate) fn custom_emoji_picture(
    id: Snowflake,
    size: f32,
    window: &Window,
    cx: &App,
) -> AnyElement {
    img(picture_for_box(
        DownloadableFile::Icon(id),
        size,
        size,
        picture_animation(cx),
        window,
    ))
    .flex_none()
    .size(length(size))
    .object_fit(ObjectFit::Contain)
    .into_any_element()
}

impl Render for EmojiPicker {
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let words = catalogue.emoji_picker();
        let query = self.search.read(cx).value().trim().to_owned();
        let has_emoji = self.emoji_count() > 0;
        let is_search_focused = self.search.read(cx).focus_handle(cx).is_focused(window);
        // A sunken pill: a shade along its inner top edge, its text on a quiet dotted rule.
        let search_row = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(length(SPACE_XS))
            .h(length(COMPONENT_EMOJI_PICKER_SEARCH_PILL_HEIGHT))
            .px(length(COMPONENT_EMOJI_PICKER_SEARCH_PADDING_INLINE))
            .rounded(length(COMPONENT_EMOJI_PICKER_SEARCH_RADIUS))
            .bg(color(tokens.component_emoji_picker_search_background))
            .shadow(vec![BoxShadow {
                color: color(tokens.component_emoji_picker_search_shade),
                offset: point(px(0.0), px(COMPONENT_EMOJI_PICKER_SEARCH_SHADE_DEPTH)),
                blur_radius: px(0.0),
                spread_radius: px(0.0),
                inset: true,
            }])
            .child(icon(
                IconName::MagnifyingGlass,
                COMPONENT_CONTEXT_MENU_ITEM_ICON_SIZE,
                color(tokens.component_emoji_picker_search_placeholder),
            ))
            .child(
                with_type(div(), TYPE_BODY)
                    .relative()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .text_color(color(tokens.component_emoji_picker_search_text))
                    .child(dotted_rule(color(
                        tokens.component_emoji_picker_search_rule_color,
                    )))
                    .child(Input::new(&self.search).appearance(false).aria_label(
                        SharedString::from(format!("{}, {}", words.search(), words.help())),
                    )),
            )
            .when(
                is_search_focused && window.last_input_was_keyboard(),
                |row| row.child(inset_focus_ring(COMPONENT_EMOJI_PICKER_SEARCH_RADIUS, cx)),
            );
        let bar = (self.is_browsing(cx) && has_emoji).then(|| self.render_category_bar(window, cx));
        let preview = self.render_preview(window, cx);
        let picker = cx.entity();
        let body = if has_emoji {
            div()
                .id("emoji-grid")
                .role(Role::Group)
                .aria_label(words.label())
                .track_focus(&self.grid_focus)
                .on_key_down(cx.listener(Self::on_grid_key_down))
                .flex_1()
                .min_h_0()
                .child(
                    gpui::list(self.list.clone(), move |index, window, cx| {
                        picker.update(cx, |picker, cx| picker.render_line(index, window, cx))
                    })
                    .size_full(),
                )
                .into_any_element()
        } else {
            with_type(div(), TYPE_BODY)
                .id("emoji-no-results")
                .live_polite(words.no_results(&query))
                .p(length(SPACE_XS))
                .text_color(color(tokens.component_emoji_picker_empty_text))
                .child(words.no_results(&query))
                .into_any_element()
        };

        let card = div()
            .id("emoji-picker")
            .role(Role::Dialog)
            .aria_label(words.label())
            .track_focus(&self.focus_handle)
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(Self::down_in_search))
            .on_action(cx.listener(|_, _: &CloseEmojiPicker, _, cx| {
                cx.emit(EmojiPickerEvent::Dismissed {
                    should_return_focus: true,
                });
            }))
            // Tab stays inside, as in the web's popover, until Esc or a click outside.
            .on_action(cx.listener(|picker, _: &FocusNextControl, window, cx| {
                focus_next_inside(&picker.focus_handle, window, cx);
            }))
            .on_action(cx.listener(|picker, _: &FocusPreviousControl, window, cx| {
                focus_previous_inside(&picker.focus_handle, window, cx);
            }))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| {
                cx.emit(EmojiPickerEvent::Dismissed {
                    should_return_focus: false,
                });
            }))
            // A right-click inside must not reach what lies under it.
            .on_mouse_down(gpui::MouseButton::Right, |_, _, cx| cx.stop_propagation())
            // Clicks inside never reach what lies under it (a dialog's scrim closes the dialog).
            .occlude()
            .flex()
            .flex_col()
            .gap(length(COMPONENT_EMOJI_PICKER_GAP))
            .w(length(COMPONENT_EMOJI_PICKER_WIDTH))
            .h(length(COMPONENT_EMOJI_PICKER_HEIGHT))
            .p(length(COMPONENT_EMOJI_PICKER_PADDING))
            .rounded(length(COMPONENT_EMOJI_PICKER_RADIUS))
            .border(length(COMPONENT_EMOJI_PICKER_BORDER_WIDTH))
            .border_color(color(tokens.component_emoji_picker_border))
            .bg(color(tokens.component_emoji_picker_background))
            .shadow(shadow(tokens.component_emoji_picker_shadow))
            .child(search_row)
            .children(bar)
            .child(body)
            .children(preview);
        // Drops in, as the web's `mw-drop-in`; nothing moves under reduced motion.
        let card = if cx.reduce_motion() {
            card.into_any_element()
        } else {
            let drop_distance = SPACE_2XS;
            card.with_animation(
                "emoji-picker-enter",
                Animation::new(Duration::from_millis(MOTION_DURATION_FAST.0))
                    .with_easing(|progress| easing(MOTION_EASING_ENTER).sample(progress)),
                move |card, progress| {
                    card.mt(-length(drop_distance * (1.0 - progress)))
                        .opacity(progress)
                },
            )
            .into_any_element()
        };
        deferred(
            anchored()
                .position(self.position)
                .snap_to_window_with_margin(px(COMPONENT_CONTEXT_MENU_VIEWPORT_MARGIN))
                .child(card),
        )
        .with_priority(self.draw_priority)
    }
}

impl std::fmt::Debug for EmojiPicker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EmojiPicker")
            .field("sections", &self.sections.len())
            .field("active_index", &self.active_index)
            .finish_non_exhaustive()
    }
}

// ---- Recently used emoji (recent-emoji.svelte.ts) ----

/// The emoji `user_id` picked lately, latest first; none until the preferences are read.
#[must_use]
pub fn recent_emoji(user_id: Option<Snowflake>, cx: &App) -> Vec<String> {
    user_id
        .zip(preferences(cx))
        .map(|(user_id, preferences)| preferences.recent_emoji_of(user_id).to_vec())
        .unwrap_or_default()
}

/// Called for every built-in emoji the user adds, from the picker, a quick reaction or the
/// composer's suggestions; server emoji are not remembered, as on the web.
pub fn note_emoji_used(user_id: Option<Snowflake>, emoji: &str, cx: &mut App) {
    if let Some(user_id) = user_id {
        let emoji = emoji.to_owned();
        change_preferences(cx, move |preferences| {
            preferences.remember_emoji(user_id, &emoji);
        });
    }
}

// ---- The first opening ----

/// How long after the shell opens the picker's first page is painted ahead: past start-up and the
/// open channel's first history page.
const ATLAS_WARM_UP_DELAY: Duration = Duration::from_secs(3);
/// Emoji painted per frame, and the wait between two such frames. A colour emoji costs about
/// 0.45 ms the first time (Windows, measured), so a batch stays well under a frame.
const ATLAS_WARM_UP_BATCH: usize = 8;
const ATLAS_WARM_UP_GAP: Duration = Duration::from_millis(100);

/// Paints the picker's first page once, invisibly and a few emoji a frame, some time after the
/// shell opens. GPUI draws a colour emoji into the window's glyph atlas, on the main thread, the
/// first time it is painted: without this, the picker's first opening took one 40 ms frame
/// (Windows, `docs/performance/2026-12/desktop.md`).
pub struct EmojiAtlasWarmUp {
    /// Still to paint, the next batch at the end.
    remaining: Vec<String>,
    batch: Vec<String>,
    /// The batch has been drawn since it was set (a minimized window draws nothing).
    is_batch_drawn: bool,
    /// The preview's emoji, at its own size, with the first batch.
    preview: Option<String>,
    /// The delay, then the next batch once one is drawn. Only a drawn frame schedules the next
    /// batch, so a minimized window costs no wake-up.
    pending_step: Option<Task<()>>,
}

impl std::fmt::Debug for EmojiAtlasWarmUp {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EmojiAtlasWarmUp")
            .field("remaining", &self.remaining.len())
            .field("batch", &self.batch.len())
            .field("is_step_pending", &self.pending_step.is_some())
            .finish_non_exhaustive()
    }
}

impl EmojiAtlasWarmUp {
    /// `recent_source` gives the recent emoji as the picker gets them ([`recent_emoji`]); it is
    /// read after the delay, once the session has its user and preferences.
    pub fn new(
        recent_source: impl FnOnce(&App) -> Vec<String> + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let step = cx.spawn(async move |warm_up, cx| {
            cx.background_executor().timer(ATLAS_WARM_UP_DELAY).await;
            let _ = warm_up.update(cx, |warm_up, cx| {
                warm_up.remaining = first_page_to_warm_up(&recent_source(cx));
                warm_up.preview = warm_up.remaining.last().cloned();
                warm_up.take_next_batch(cx);
            });
        });
        Self {
            remaining: Vec::new(),
            batch: Vec::new(),
            is_batch_drawn: false,
            preview: None,
            pending_step: Some(step),
        }
    }

    fn take_next_batch(&mut self, cx: &mut Context<Self>) {
        if self.is_batch_drawn {
            self.preview = None;
        }
        let next = self.remaining.len().saturating_sub(ATLAS_WARM_UP_BATCH);
        self.batch = self.remaining.split_off(next);
        self.is_batch_drawn = false;
        cx.notify();
    }
}

/// The picker's first page, recent emoji first, the next one to paint at the end.
fn first_page_to_warm_up(recent: &[String]) -> Vec<String> {
    // A page's rows at most: the search field, the bar and the headings take some.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // A dozen rows.
    let first_page = EMOJI_PICKER_COLUMNS
        * (COMPONENT_EMOJI_PICKER_HEIGHT / COMPONENT_EMOJI_PICKER_CELL_SIZE).ceil() as usize;
    let mut page: Vec<String> = picker_sections("", recent, None)
        .into_iter()
        .flat_map(|section| section.emoji)
        .filter_map(|emoji| match emoji {
            PickerEmoji::Unicode(emoji) => Some(emoji),
            PickerEmoji::Custom(_) => None,
        })
        .take(first_page)
        .collect();
    page.reverse();
    page
}

impl Render for EmojiAtlasWarmUp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.batch.is_empty() && !self.is_batch_drawn {
            self.is_batch_drawn = true;
            self.pending_step = Some(cx.spawn(async move |warm_up, cx| {
                cx.background_executor().timer(ATLAS_WARM_UP_GAP).await;
                let _ = warm_up.update(cx, Self::take_next_batch);
            }));
        }
        let emoji_at = |emoji: &String, size: f32| {
            div()
                .text_size(length(size))
                .line_height(length(size))
                .child(emoji.clone())
        };
        // Inside the window, where text is painted, but transparent and without a hitbox. Laid
        // out as the picker's cells are, so the glyphs land in the atlas at the same size.
        div()
            .absolute()
            .top_0()
            .left_0()
            .w(length(COMPONENT_EMOJI_PICKER_WIDTH))
            .flex()
            .flex_wrap()
            .opacity(0.0)
            .children(
                self.batch
                    .iter()
                    .map(|emoji| emoji_at(emoji, COMPONENT_EMOJI_PICKER_EMOJI_SIZE)),
            )
            .children(
                self.preview
                    .iter()
                    .filter(|_| !self.batch.is_empty())
                    .map(|emoji| emoji_at(emoji, COMPONENT_EMOJI_PICKER_PREVIEW_EMOJI_SIZE)),
            )
    }
}

#[cfg(test)]
mod tests;
