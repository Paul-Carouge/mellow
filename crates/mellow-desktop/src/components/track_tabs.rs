//! `TrackTabs.svelte`: tabs on a dotted track (owner's validated mockup `server_da3`, 2026-12-08). A
//! thick apricot bar underlines exactly the chosen word and a bead sits under its middle, both
//! springing to the next word; a count is a superscript after the word, so it never moves the bar.
//! One Tab stop for the list; Left and Right move and choose (wrapping), Home and End jump.

use std::sync::Arc;

use gpui::{
    App, Bounds, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, prelude::FluentBuilder as _,
    px,
};
use gpui_base::motion::{Spring, spring};
use mellow_client_core::interface_sounds::InterfaceSound;

use super::{
    child_id, colour_transition, focus_ring, is_focus_visible, next_tab_index, remembered_hover,
    settings_rule, with_type,
};
use crate::interface_sounds::play_interface_sound;
use crate::theme::tokens::{
    COMPONENT_SERVER_SETTINGS_RULE_DOT_SIZE, COMPONENT_SERVER_SETTINGS_TRACK_BAR_BOTTOM,
    COMPONENT_SERVER_SETTINGS_TRACK_BAR_HEIGHT, COMPONENT_SERVER_SETTINGS_TRACK_COUNT_OFFSET_X,
    COMPONENT_SERVER_SETTINGS_TRACK_COUNT_OFFSET_Y,
    COMPONENT_SERVER_SETTINGS_TRACK_COUNT_PADDING_INLINE,
    COMPONENT_SERVER_SETTINGS_TRACK_COUNT_SIZE, COMPONENT_SERVER_SETTINGS_TRACK_GAP,
    COMPONENT_SERVER_SETTINGS_TRACK_HEIGHT, COMPONENT_SERVER_SETTINGS_TRACK_KNOB_BOTTOM,
    COMPONENT_SERVER_SETTINGS_TRACK_KNOB_RING, COMPONENT_SERVER_SETTINGS_TRACK_KNOB_SIZE,
    COMPONENT_SERVER_SETTINGS_TRACK_PADDING_BOTTOM, COMPONENT_SERVER_SETTINGS_TRACK_RULE_BOTTOM,
    MOTION_DURATION_SPRING, MOTION_SPRING_SETTLE_DAMPING_RATIO, RADIUS_XS, TYPE_BADGE,
    TYPE_HEADING_MD,
};
use crate::theme::{animation_duration, color, length, theme};

type SelectHandler = Arc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

/// A tab: its word, an optional count, and what screen readers hear when the count says more.
#[derive(Debug, Clone)]
pub struct TrackTab {
    pub label: SharedString,
    pub count: Option<usize>,
    pub accessible_label: Option<SharedString>,
}

impl TrackTab {
    #[must_use]
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            count: None,
            accessible_label: None,
        }
    }

    #[must_use]
    pub fn count(mut self, count: usize, accessible_label: impl Into<SharedString>) -> Self {
        self.count = Some(count);
        self.accessible_label = Some(accessible_label.into());
        self
    }
}

#[derive(IntoElement)]
pub struct TrackTabs {
    id: ElementId,
    label: SharedString,
    tabs: Vec<TrackTab>,
    selected_index: usize,
    on_select: Option<SelectHandler>,
}

impl TrackTabs {
    /// `label` names the tab list for screen readers.
    #[must_use]
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        tabs: Vec<TrackTab>,
        selected_index: usize,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tabs,
            selected_index,
            on_select: None,
        }
    }

    #[must_use]
    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Arc::new(handler));
        self
    }
}

fn indexed_id(parent: &ElementId, prefix: &str, index: usize) -> ElementId {
    ElementId::NamedChild(
        Arc::new(parent.clone()),
        SharedString::from(format!("{prefix}-{index}")),
    )
}

/// Writes its parent's bounds each frame, and draws again when they moved (fonts, resizes).
pub(crate) fn noticing_bounds(bounds: Entity<Option<Bounds<Pixels>>>) -> impl IntoElement {
    canvas(
        move |drawn, window, cx| {
            let has_moved = bounds.update(cx, |remembered, _| {
                let has_moved = *remembered != Some(drawn);
                *remembered = Some(drawn);
                has_moved
            });
            if has_moved {
                window.refresh();
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

impl RenderOnce for TrackTabs {
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme(cx);
        let tab_count = self.tabs.len();
        let selected_index = self.selected_index;
        let tab_ids: Vec<ElementId> = (0..tab_count)
            .map(|index| indexed_id(&self.id, "tab", index))
            .collect();
        let focus_handles: Vec<FocusHandle> = tab_ids
            .iter()
            .enumerate()
            .map(|(index, tab_id)| {
                window
                    .use_keyed_state(child_id(tab_id, "focus"), cx, |_, cx| cx.focus_handle())
                    .read(cx)
                    .clone()
                    // Roving: only the chosen tab is a Tab stop.
                    .tab_stop(index == selected_index)
            })
            .collect();
        let list_bounds: Entity<Option<Bounds<Pixels>>> =
            window.use_keyed_state(child_id(&self.id, "list-bounds"), cx, |_, _| None);
        let word_bounds: Vec<Entity<Option<Bounds<Pixels>>>> = tab_ids
            .iter()
            .map(|tab_id| window.use_keyed_state(child_id(tab_id, "word-bounds"), cx, |_, _| None))
            .collect();

        let on_select = self.on_select;
        let tabs = self
            .tabs
            .into_iter()
            .enumerate()
            .map(|(index, tab)| {
                let tab_id = tab_ids[index].clone();
                let focus_handle = focus_handles[index].clone();
                let is_selected = index == selected_index;
                let hover = remembered_hover(&tab_id, window, cx);
                let target_text = if is_selected {
                    tokens.component_server_settings_track_text_selected
                } else if *hover.read(cx) {
                    tokens.component_server_settings_track_text_hover
                } else {
                    tokens.component_server_settings_track_text
                };
                let text =
                    colour_transition(child_id(&tab_id, "text"), color(target_text), window, cx);
                let is_ring_shown = is_focus_visible(&focus_handle, window);
                let on_select = on_select.clone();
                let word = div()
                    .relative()
                    .child(tab.label.clone())
                    .child(noticing_bounds(word_bounds[index].clone()))
                    .when_some(tab.count, |word, count| {
                        word.child(
                            with_type(div(), TYPE_BADGE)
                                .absolute()
                                .right(length(COMPONENT_SERVER_SETTINGS_TRACK_COUNT_OFFSET_X))
                                .top(length(COMPONENT_SERVER_SETTINGS_TRACK_COUNT_OFFSET_Y))
                                .flex()
                                .items_center()
                                .justify_center()
                                .h(length(COMPONENT_SERVER_SETTINGS_TRACK_COUNT_SIZE))
                                .min_w(length(COMPONENT_SERVER_SETTINGS_TRACK_COUNT_SIZE))
                                .px(length(COMPONENT_SERVER_SETTINGS_TRACK_COUNT_PADDING_INLINE))
                                .rounded_full()
                                .bg(color(
                                    tokens.component_server_settings_track_count_background,
                                ))
                                .text_color(color(
                                    tokens.component_server_settings_track_count_text,
                                ))
                                .child(count.to_string()),
                        )
                    });
                with_type(div(), TYPE_HEADING_MD)
                    .id(tab_id)
                    .role(Role::Tab)
                    .aria_label(tab.accessible_label.unwrap_or(tab.label))
                    .aria_selected(is_selected)
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(tab_count)
                    .track_focus(&focus_handle)
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(length(COMPONENT_SERVER_SETTINGS_TRACK_HEIGHT))
                    .text_color(text)
                    .cursor_pointer()
                    .on_hover(move |is_hovered, _, cx| {
                        hover.update(cx, |remembered, cx| {
                            *remembered = *is_hovered;
                            cx.notify();
                        });
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(on_select) = on_select.as_ref()
                            && !is_selected
                        {
                            play_interface_sound(InterfaceSound::Navigate, cx);
                            on_select(index, window, cx);
                        }
                    })
                    .child(word)
                    .when(is_ring_shown, |tab| tab.child(focus_ring(RADIUS_XS, cx)))
            })
            .collect::<Vec<_>>();

        // The bar and the bead on the settle spring; the first placement lands at once (a spring
        // starts where it is first asked to be), and reduced motion makes every move instant.
        let placement = (*list_bounds.read(cx)).zip(
            word_bounds
                .get(selected_index)
                .and_then(|bounds| *bounds.read(cx)),
        );
        let indicator = placement.map(|(list, word)| {
            let mut spring_to = |edge: usize, target: Pixels| {
                spring(
                    indexed_id(&self.id, "indicator", edge),
                    f32::from(target),
                    Spring::new(animation_duration(MOTION_DURATION_SPRING, cx))
                        .with_damping(MOTION_SPRING_SETTLE_DAMPING_RATIO),
                    window,
                    cx,
                )
            };
            let left = spring_to(0, word.origin.x - list.origin.x);
            let width = spring_to(1, word.size.width);
            let rem = window.rem_size();
            let knob = f32::from(
                length(
                    COMPONENT_SERVER_SETTINGS_TRACK_KNOB_SIZE
                        + 2.0 * COMPONENT_SERVER_SETTINGS_TRACK_KNOB_RING,
                )
                .to_pixels(rem),
            );
            let accent = color(tokens.component_server_settings_track_bar);
            [
                div()
                    .absolute()
                    .left(px(left))
                    .w(px(width))
                    .bottom(length(COMPONENT_SERVER_SETTINGS_TRACK_BAR_BOTTOM))
                    .h(length(COMPONENT_SERVER_SETTINGS_TRACK_BAR_HEIGHT))
                    .rounded_full()
                    .bg(accent),
                // The bead's ring is the page's colour, cutting it out of the bar.
                div()
                    .absolute()
                    .left(px(left + width / 2.0 - knob / 2.0))
                    .bottom(length(
                        COMPONENT_SERVER_SETTINGS_TRACK_KNOB_BOTTOM
                            - COMPONENT_SERVER_SETTINGS_TRACK_KNOB_RING,
                    ))
                    .size(px(knob))
                    .rounded_full()
                    .border(length(COMPONENT_SERVER_SETTINGS_TRACK_KNOB_RING))
                    .border_color(color(tokens.component_settings_content_background))
                    .bg(accent),
            ]
        });

        let key_handles = focus_handles;
        let key_on_select = on_select;
        div()
            .id(self.id.clone())
            .role(Role::TabList)
            .aria_label(self.label)
            .relative()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(length(COMPONENT_SERVER_SETTINGS_TRACK_GAP))
            .pb(length(COMPONENT_SERVER_SETTINGS_TRACK_PADDING_BOTTOM))
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }
                let Some(next) = next_tab_index(&event.keystroke.key, selected_index, tab_count)
                else {
                    return;
                };
                cx.stop_propagation();
                if let Some(handle) = key_handles.get(next) {
                    window.focus(handle, cx);
                }
                if next != selected_index
                    && let Some(on_select) = key_on_select.as_ref()
                {
                    play_interface_sound(InterfaceSound::Navigate, cx);
                    on_select(next, window, cx);
                }
            })
            .children(tabs)
            .child(
                settings_rule(cx)
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(length(COMPONENT_SERVER_SETTINGS_TRACK_RULE_BOTTOM))
                    .h(length(COMPONENT_SERVER_SETTINGS_RULE_DOT_SIZE)),
            )
            .child(noticing_bounds(list_bounds))
            .children(indicator.into_iter().flatten())
    }
}

debug_without_callbacks!(TrackTabs, id, label);
