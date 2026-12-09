//! `Button.svelte`, `button-variants.ts` and `IconButton.svelte` (DESIGN.md §6.1, §6.2).

use std::sync::Arc;
use std::time::Duration;

use mellow_client_core::interface_sounds::InterfaceSound;

use gpui::{
    Animation, AnimationExt as _, App, BoxShadow, Corners, Div, ElementId, Entity, FocusHandle,
    Hsla, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels,
    RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Toggled, Transformation, Window, div, linear_color_stop, linear_gradient, point,
    prelude::FluentBuilder as _, px, radians, relative, size,
};
use gpui_base::motion::{Spring, Transition, spring, transition};

use super::{
    ActivationHandler, Tooltip, child_id, colour_transition, easing, focus_ring, focus_ring_around,
    icon, is_focus_visible, remembered_focus_handle, remembered_hover, with_type,
};
use crate::interface_sounds::play_interface_sound;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_BUTTON_DISABLED_OPACITY, COMPONENT_BUTTON_DISK_INSET, COMPONENT_BUTTON_DISK_SIZE,
    COMPONENT_BUTTON_GLEAM_DURATION, COMPONENT_BUTTON_GLEAM_LOOP_PERIOD,
    COMPONENT_BUTTON_GLEAM_WIDTH, COMPONENT_BUTTON_HEIGHT, COMPONENT_BUTTON_HEIGHT_LARGE,
    COMPONENT_BUTTON_HEIGHT_SMALL, COMPONENT_BUTTON_LIFT_SPRING_DAMPING,
    COMPONENT_BUTTON_LIFT_SPRING_RESPONSE, COMPONENT_BUTTON_LIP_HEIGHT,
    COMPONENT_BUTTON_LIP_HEIGHT_HOVER, COMPONENT_BUTTON_LIP_HEIGHT_PRESSED,
    COMPONENT_BUTTON_PADDING_INLINE, COMPONENT_BUTTON_RADIUS,
    COMPONENT_CHAT_HEADER_ROUND_LIP_HEIGHT, COMPONENT_CHAT_HEADER_ROUND_LIP_HEIGHT_PRESSED,
    COMPONENT_ICON_BUTTON_ICON_HOVER_ROTATION, COMPONENT_ICON_BUTTON_ICON_HOVER_SCALE,
    COMPONENT_ICON_BUTTON_ICON_PRESSED_SCALE, COMPONENT_ICON_BUTTON_ICON_SPRING_DAMPING,
    COMPONENT_ICON_BUTTON_ICON_SPRING_RESPONSE, COMPONENT_ICON_BUTTON_RADIUS_BOTTOM_LEFT,
    COMPONENT_ICON_BUTTON_RADIUS_BOTTOM_RIGHT, COMPONENT_ICON_BUTTON_RADIUS_TOP_LEFT,
    COMPONENT_ICON_BUTTON_RADIUS_TOP_RIGHT, DARK_THEME, MOTION_EASING_ENTER, MOTION_PRESS_OFFSET,
    SPACE_2XS, SPACE_XS, TYPE_BUTTON, ThemeTokens,
};
use crate::theme::{animation_duration, color, delay, length, theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Danger,
    /// Cancel and other quiet actions beside a primary one.
    Ghost,
    /// Standing on an accent bar (the jump bar): a cream pill on its own lip.
    OnAccent,
    /// Cancel in a framed dialog (owner's mockups, 2026-12-08): a dark pebble pill on a black lip.
    Dark,
}

/// 40 px is the desktop default; 44 px is the web's touch size; 32 px fits dense rows (§6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonSize {
    Small,
    Default,
    Large,
}

impl ButtonSize {
    fn height(self) -> f32 {
        match self {
            Self::Small => COMPONENT_BUTTON_HEIGHT_SMALL,
            Self::Default => COMPONENT_BUTTON_HEIGHT,
            Self::Large => COMPONENT_BUTTON_HEIGHT_LARGE,
        }
    }
}

/// Fill, fill under the pointer, fill while pressed and label colour of a button, and the solid
/// lip under a filled one (its pressable depth).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ButtonColours {
    pub rest: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    pub label: Hsla,
    /// The label under the pointer: a quiet button takes the accent there.
    pub label_hover: Hsla,
    pub lip: Option<Hsla>,
}

/// `buttonVariantClasses`: a disabled or busy filled button takes the disabled wash instead of a
/// dimmed fill, which made apricot read as brown; a ghost has no fill to swap, so it dims.
pub(crate) fn button_colours(
    variant: ButtonVariant,
    is_disabled: bool,
    tokens: &ThemeTokens,
) -> ButtonColours {
    let transparent = Hsla::transparent_black();
    if is_disabled && variant != ButtonVariant::Ghost {
        let wash = color(tokens.component_button_disabled_background);
        return ButtonColours {
            rest: wash,
            hover: wash,
            pressed: wash,
            label: color(tokens.component_button_disabled_text),
            label_hover: color(tokens.component_button_disabled_text),
            // Flat: nothing to press.
            lip: None,
        };
    }
    let (rest, hover, pressed, label, lip) = match variant {
        ButtonVariant::Primary => (
            tokens.component_button_primary_background,
            tokens.component_button_primary_background_hover,
            tokens.component_button_primary_background_pressed,
            tokens.component_button_primary_text,
            tokens.component_button_primary_lip,
        ),
        ButtonVariant::Secondary => (
            tokens.component_button_secondary_background,
            tokens.component_button_secondary_background_hover,
            tokens.component_button_secondary_background_hover,
            tokens.component_button_secondary_text,
            tokens.component_button_secondary_lip,
        ),
        ButtonVariant::Danger => (
            tokens.component_button_danger_background,
            tokens.component_button_danger_background_hover,
            tokens.component_button_danger_background_hover,
            tokens.component_button_danger_text,
            tokens.component_button_danger_lip,
        ),
        ButtonVariant::OnAccent => (
            tokens.component_button_on_accent_background,
            tokens.component_button_on_accent_background_hover,
            tokens.component_button_on_accent_background,
            tokens.component_button_on_accent_text,
            tokens.component_button_on_accent_lip,
        ),
        ButtonVariant::Dark => (
            tokens.component_button_dark_background,
            tokens.component_button_dark_background_hover,
            tokens.component_button_dark_background_hover,
            tokens.component_button_dark_text,
            tokens.component_button_dark_lip,
        ),
        ButtonVariant::Ghost => {
            // Under the pointer, the accent's soft wash and ink, as an icon button's.
            let hover = if is_disabled {
                transparent
            } else {
                color(tokens.component_icon_button_background_hover)
            };
            let label = color(tokens.color_text_normal);
            return ButtonColours {
                // The hover colour at no opacity, so the fade does not pass through black.
                rest: Hsla { a: 0.0, ..hover },
                hover,
                pressed: hover,
                label,
                label_hover: if is_disabled {
                    label
                } else {
                    color(tokens.component_icon_button_icon_hover)
                },
                lip: None,
            };
        }
    };
    ButtonColours {
        rest: color(rest),
        hover: color(hover),
        pressed: color(pressed),
        label: color(label),
        label_hover: color(label),
        lip: Some(color(lip)),
    }
}

/// When a filled button's gleam sweeps across it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gleam {
    UnderPointer,
    /// On its own now and then too, not only under the pointer.
    Looping,
}

/// A text button. Disabled and busy buttons stay focusable (`aria-disabled`), so focus is not lost
/// while an action runs; activating them does nothing.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    accessible_label: Option<SharedString>,
    /// Its own shortcut, for screen readers ("Escape").
    key_shortcuts: Option<SharedString>,
    /// Whether what it discloses is open, for a disclosure button.
    expanded: Option<bool>,
    /// A name tests find it by.
    debug_selector: Option<&'static str>,
    variant: ButtonVariant,
    size: ButtonSize,
    is_disabled: bool,
    is_full_width: bool,
    /// Shown instead of the label, which then names it (a square button, as the profile's More).
    icon: Option<(IconName, f32)>,
    /// Shown before the label (Answer's phone); with `true`, in a round disk at the button's start
    /// ("Save", owner's mockups 2026-12-08).
    leading_icon: Option<(IconName, f32, bool)>,
    /// At least this wide, its label centred in what the disk leaves (a framed dialog's action).
    min_width: Option<f32>,
    /// Instead of the variant's: a quiet button on a surface of its own (the unsaved bar's pill).
    colours: Option<ButtonColours>,
    focus_handle: Option<FocusHandle>,
    is_pointer_only: bool,
    gleam: Gleam,
    on_click: Option<ActivationHandler>,
}

impl Button {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            accessible_label: None,
            key_shortcuts: None,
            expanded: None,
            debug_selector: None,
            variant: ButtonVariant::Secondary,
            size: ButtonSize::Default,
            is_disabled: false,
            is_full_width: false,
            icon: None,
            leading_icon: None,
            min_width: None,
            colours: None,
            focus_handle: None,
            is_pointer_only: false,
            gleam: Gleam::UnderPointer,
            on_click: None,
        }
    }

    /// The gleam sweeps across it once per `component.button.gleam-loop-period`, inviting a
    /// click (the update window's Update and restart); a filled, enabled button only.
    #[must_use]
    pub fn looping_gleam(mut self) -> Self {
        self.gleam = Gleam::Looping;
        self
    }

    /// Leaves it out of the Tab order: it sits on a surface only the pointer opens (the hover card).
    #[must_use]
    pub fn pointer_only(mut self) -> Self {
        self.is_pointer_only = true;
        self
    }

    /// `icon` at `icon_size` before the label.
    #[must_use]
    pub fn leading_icon(mut self, icon: IconName, icon_size: f32) -> Self {
        self.leading_icon = Some((icon, icon_size, false));
        self
    }

    /// At least `width` wide, the label centred in the room beside the leading icon.
    #[must_use]
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = Some(width);
        self
    }

    /// Puts the leading icon (set before) in a round disk at the button's start.
    #[must_use]
    pub fn icon_in_disk(mut self) -> Self {
        if let Some((_, _, in_disk)) = self.leading_icon.as_mut() {
            *in_disk = true;
        }
        self
    }

    /// Colours of its own instead of the variant's.
    #[must_use]
    pub(crate) fn colours(mut self, colours: ButtonColours) -> Self {
        self.colours = Some(colours);
        self
    }

    /// A square button showing `icon` at `icon_size`: the label becomes its accessible name and
    /// tooltip.
    #[must_use]
    pub fn icon_only(mut self, icon: IconName, icon_size: f32) -> Self {
        self.icon = Some((icon, icon_size));
        self
    }

    #[must_use]
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    #[must_use]
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    #[must_use]
    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    #[must_use]
    pub fn full_width(mut self) -> Self {
        self.is_full_width = true;
        self
    }

    /// The name read out instead of the visible text, when that text alone does not say whom
    /// the button acts on ("Unblock" on a row).
    #[must_use]
    pub fn key_shortcuts(mut self, key_shortcuts: impl Into<SharedString>) -> Self {
        self.key_shortcuts = Some(key_shortcuts.into());
        self
    }

    #[must_use]
    pub fn debug_selector(mut self, selector: &'static str) -> Self {
        self.debug_selector = Some(selector);
        self
    }

    /// Makes it a disclosure button, telling screen readers whether its panel is open.
    #[must_use]
    pub fn expanded(mut self, is_open: bool) -> Self {
        self.expanded = Some(is_open);
        self
    }

    #[must_use]
    pub fn accessible_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessible_label = Some(label.into());
        self
    }

    /// A handle the host focuses itself (a dialog's first control).
    #[must_use]
    pub fn track_focus(mut self, focus_handle: &FocusHandle) -> Self {
        self.focus_handle = Some(focus_handle.clone());
        self
    }

    #[must_use]
    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Arc::new(handler));
        self
    }
}

impl RenderOnce for Button {
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme(cx);
        let colours = self
            .colours
            .unwrap_or_else(|| button_colours(self.variant, self.is_disabled, tokens));
        let focus_handle = match self.focus_handle {
            Some(focus_handle) => focus_handle.tab_stop(true),
            None => remembered_focus_handle(&self.id, window, cx),
        };
        let pointer = PointerState::remembered(&self.id, window, cx);
        let (is_hovered, is_pressed) = pointer.read(self.is_disabled, cx);
        let lip = colours.lip;
        let gleam_progress = lip
            .filter(|_| !cx.reduce_motion())
            .and_then(|_| gleam_progress(&self.id, window, cx));
        let gleam_colour = color(tokens.component_button_gleam);
        let looping_gleam_id = (self.gleam == Gleam::Looping
            && lip.is_some()
            && gleam_progress.is_none()
            && !cx.reduce_motion())
        .then(|| child_id(&self.id, "looping-gleam"));
        let (background, label_colour) =
            eased_colours(&self.id, colours, is_hovered, is_pressed, window, cx);
        let lift = lift(
            &self.id,
            is_hovered && lip.is_some(),
            is_pressed,
            window,
            cx,
        );
        let icon_wake = icon_wake(&self.id, is_hovered, is_pressed, window, cx);
        let is_ring_shown = !self.is_pointer_only && is_focus_visible(&focus_handle, window);
        let is_disabled = self.is_disabled;
        let on_click = self.on_click;
        let height = self.size.height();
        let label = self.label.clone();

        let button = with_type(div(), TYPE_BUTTON)
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.accessible_label.unwrap_or_else(|| self.label.clone()))
            .when_some(self.key_shortcuts, |button, shortcuts| {
                button.aria_keyshortcuts(shortcuts)
            })
            .when_some(self.expanded, |button, is_open| {
                button.aria_expanded(is_open)
            })
            .when_some(self.debug_selector, |button, selector| {
                button.debug_selector(move || selector.to_owned())
            })
            .when(!self.is_pointer_only, |button| {
                button.track_focus(&focus_handle)
            })
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(length(height))
            // A short label ("OK") still makes a square button at least.
            .min_w(length(height))
            .px(length(COMPONENT_BUTTON_PADDING_INLINE))
            .rounded(length(COMPONENT_BUTTON_RADIUS))
            .bg(background)
            .text_color(label_colour)
            .when(self.is_full_width, gpui::Styled::w_full)
            .when(
                is_disabled && self.variant == ButtonVariant::Ghost,
                |button| button.opacity(COMPONENT_BUTTON_DISABLED_OPACITY),
            )
            .map(|button| match lip {
                // A filled button stands on its lip: it rises onto a taller one under the pointer
                // and sinks onto a thinner one when pressed, its lower edge staying put.
                Some(lip) => {
                    let lip_height = lip_height(lift);
                    button
                        .top(length(COMPONENT_BUTTON_LIP_HEIGHT - lip_height))
                        .shadow(lip_shadow(lip, lip_height, window.rem_size()))
                }
                None => button.top(length(MOTION_PRESS_OFFSET * (-lift).max(0.0))),
            })
            .when(!is_disabled, gpui::Styled::cursor_pointer)
            .on_click(move |_, window, cx| {
                if let Some(on_click) = on_click.as_ref().filter(|_| !is_disabled) {
                    play_interface_sound(InterfaceSound::Press, cx);
                    on_click(window, cx);
                }
            })
            .when_some(gleam_progress, |button, progress| {
                // Before the label, so the light passes under the words.
                button.child(gleam(progress, height, gleam_colour))
            })
            .when_some(looping_gleam_id, |button, id| {
                button.child(looping_gleam(id, height, gleam_colour))
            })
            .map(|button| match self.icon {
                Some((glyph, icon_size)) => button
                    .w(length(height))
                    .px_0()
                    .tooltip(move |_, cx| Tooltip::view(label.clone(), cx))
                    .tooltip_show_delay(Tooltip::show_delay())
                    .child(icon(glyph, icon_size, label_colour).with_transformation(icon_wake)),
                None => button
                    .when_some(
                        self.leading_icon,
                        |button, (glyph, icon_size, is_in_disk)| {
                            let glyph =
                                icon(glyph, icon_size, label_colour).with_transformation(icon_wake);
                            if is_in_disk {
                                button
                                    .gap(length(SPACE_XS))
                                    .pl(length(COMPONENT_BUTTON_DISK_INSET))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_none()
                                            .items_center()
                                            .justify_center()
                                            .size(length(COMPONENT_BUTTON_DISK_SIZE))
                                            .rounded_full()
                                            .bg(color(tokens.component_button_disk_background))
                                            .child(glyph),
                                    )
                            } else {
                                button.gap(length(SPACE_2XS)).child(glyph)
                            }
                        },
                    )
                    .map(|button| match self.min_width {
                        Some(width) => button
                            .min_w(length(width))
                            .child(div().flex_1().text_center().child(self.label)),
                        None => button.child(self.label),
                    }),
            })
            .when(is_ring_shown, |button| {
                button.child(focus_ring(COMPONENT_BUTTON_RADIUS, cx))
            });
        pointer.track(button, true)
    }
}

/// The fill and label a button eases towards from where the pointer is.
fn eased_colours(
    id: &ElementId,
    colours: ButtonColours,
    is_hovered: bool,
    is_pressed: bool,
    window: &mut Window,
    cx: &mut App,
) -> (Hsla, Hsla) {
    let background = colour_transition(
        child_id(id, "background"),
        if is_pressed {
            colours.pressed
        } else if is_hovered {
            colours.hover
        } else {
            colours.rest
        },
        window,
        cx,
    );
    let label = colour_transition(
        child_id(id, "label"),
        if is_hovered {
            colours.label_hover
        } else {
            colours.label
        },
        window,
        cx,
    );
    (background, label)
}

/// Whether the pointer is over a button and holding it down, remembered across frames so the
/// springs know where to go.
struct PointerState {
    hover: Entity<bool>,
    press: Entity<bool>,
    arrivals: Entity<f32>,
}

impl PointerState {
    fn remembered(id: &ElementId, window: &mut Window, cx: &mut App) -> Self {
        Self {
            hover: remembered_hover(id, window, cx),
            press: window.use_keyed_state(child_id(id, "press"), cx, |_, _| false),
            arrivals: remembered_hover_arrivals(id, window, cx),
        }
    }

    /// Hovered and pressed; a disabled button is neither.
    fn read(&self, is_disabled: bool, cx: &App) -> (bool, bool) {
        let is_hovered = *self.hover.read(cx) && !is_disabled;
        (is_hovered, is_hovered && *self.press.read(cx))
    }

    /// Follows the pointer on `element`; `counts_arrivals` feeds the gleam.
    fn track(self, element: Stateful<Div>, counts_arrivals: bool) -> Stateful<Div> {
        let Self {
            hover,
            press,
            arrivals,
        } = self;
        let (press_down, press_up, press_up_out) = (press.clone(), press.clone(), press.clone());
        element
            .on_hover(move |is_hovered, _, cx| {
                set_remembered(&hover, *is_hovered, cx);
                if !*is_hovered {
                    set_remembered(&press, false, cx);
                } else if counts_arrivals {
                    arrivals.update(cx, |count, cx| {
                        *count += 1.0;
                        cx.notify();
                    });
                }
            })
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                set_remembered(&press_down, true, cx);
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                set_remembered(&press_up, false, cx);
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                set_remembered(&press_up_out, false, cx);
            })
    }
}

fn set_remembered(state: &Entity<bool>, value: bool, cx: &mut App) {
    state.update(cx, |remembered, cx| {
        if *remembered != value {
            *remembered = value;
            cx.notify();
        }
    });
}

/// Where a button stands, on a spring: 1 risen under the pointer, -1 pressed down, 0 at rest.
/// Reduced motion keeps the press but drops the rise.
fn lift(
    id: &ElementId,
    can_rise: bool,
    is_pressed: bool,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let target = if is_pressed {
        -1.0_f32
    } else if can_rise && !cx.reduce_motion() {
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

/// How much lip shows under a filled button standing at `lift`.
fn lip_height(lift: f32) -> f32 {
    let travel = if lift >= 0.0 {
        COMPONENT_BUTTON_LIP_HEIGHT_HOVER - COMPONENT_BUTTON_LIP_HEIGHT
    } else {
        COMPONENT_BUTTON_LIP_HEIGHT - COMPONENT_BUTTON_LIP_HEIGHT_PRESSED
    };
    (COMPONENT_BUTTON_LIP_HEIGHT + travel * lift).max(0.0)
}

/// The solid lip under a filled button: a shadow without blur, `height` below it, scaled with the
/// text size like the rest of the layout.
pub(crate) fn lip_shadow(colour: Hsla, height: f32, rem_size: Pixels) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: colour,
        offset: point(px(0.0), length(height).to_pixels(rem_size)),
        blur_radius: px(0.0),
        spread_radius: px(0.0),
        inset: false,
    }]
}

/// How many times the pointer arrived on the button, as a number the gleam eases towards.
fn remembered_hover_arrivals(
    id: &ElementId,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Entity<f32> {
    window.use_keyed_state(child_id(id, "hover-arrivals"), cx, |_, _| 0.0)
}

/// How far the gleam has swept since the pointer last arrived, from 0 to 1, or `None` once it
/// has passed: each arrival eases a counter one step further, and the step's progress is the sweep.
fn gleam_progress(id: &ElementId, window: &mut Window, cx: &mut App) -> Option<f32> {
    let arrivals = *remembered_hover_arrivals(id, window, cx).read(cx);
    let policy = Transition::new(animation_duration(COMPONENT_BUTTON_GLEAM_DURATION, cx))
        .easing(easing(MOTION_EASING_ENTER));
    let swept = transition(child_id(id, "gleam"), arrivals, policy, window, cx);
    let progress = swept - (arrivals - 1.0);
    (arrivals >= 1.0 && progress < 1.0).then_some(progress)
}

/// Frames per second of an endless loop (the gleam, the update window's progress), as the call
/// view's breath and the live share's sweep.
pub(crate) const LOOPING_ANIMATION_FRAMES_PER_SECOND: f32 = 30.0;

/// The gleam again and again: one sweep (`gleam-duration`) at the start of each
/// `gleam-loop-period`, then rest.
fn looping_gleam(id: ElementId, height: f32, colour: Hsla) -> impl IntoElement {
    let period = delay(COMPONENT_BUTTON_GLEAM_LOOP_PERIOD);
    let sweep_share = Duration::from_millis(COMPONENT_BUTTON_GLEAM_DURATION.0).as_secs_f32()
        / period.as_secs_f32();
    let sweep_easing = easing(MOTION_EASING_ENTER);
    div().absolute().inset_0().with_animation(
        id,
        // Capped as the app's other endless loops: it may run for hours behind an open window.
        Animation::new(period)
            .repeat()
            .with_max_fps(LOOPING_ANIMATION_FRAMES_PER_SECOND),
        move |band, elapsed| {
            let progress = elapsed / sweep_share;
            band.when(progress < 1.0, |band| {
                band.child(gleam(sweep_easing.sample(progress), height, colour))
            })
        },
    )
}

/// The light sweeping across a filled button, end to end: a soft band as tall as the button and
/// no wider, rounded like it, whose centre runs between the centres of the pill's round ends, so
/// it always fits inside them (GPUI clips to rectangles only). It fades in and out at the ends.
fn gleam(progress: f32, height: f32, colour: Hsla) -> impl IntoElement {
    let band_width = COMPONENT_BUTTON_GLEAM_WIDTH.min(height);
    let half_width = length(band_width / 2.0);
    let inset = length((height - band_width) / 2.0);
    let light = Hsla {
        a: colour.a * (progress * std::f32::consts::PI).sin(),
        ..colour
    };
    let clear = Hsla { a: 0.0, ..colour };
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(inset)
        .right(inset)
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(progress))
                .ml(-length(band_width * progress))
                .flex()
                .child(
                    div()
                        .h_full()
                        .w(half_width)
                        .rounded_l_full()
                        .bg(linear_gradient(
                            90.0,
                            linear_color_stop(clear, 0.0),
                            linear_color_stop(light, 1.0),
                        )),
                )
                .child(
                    div()
                        .h_full()
                        .w(half_width)
                        .rounded_r_full()
                        .bg(linear_gradient(
                            90.0,
                            linear_color_stop(light, 0.0),
                            linear_color_stop(clear, 1.0),
                        )),
                ),
        )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconButtonTone {
    Standard,
    /// Delete, leave: the icon turns red under the pointer.
    Danger,
}

/// A click handler given the click itself (`IconButton::on_click_event`).
type ClickEventHandler = Arc<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App)>;

/// An icon, an accessible label and a tooltip (DESIGN.md §6.2); a toggle reports its state.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: IconName,
    label: SharedString,
    size: f32,
    icon_size: f32,
    tone: IconButtonTone,
    toggled: Option<bool>,
    /// Whether the menu it opens is open, for a button that opens one.
    expanded: Option<bool>,
    /// Its own shortcut, for screen readers ("Control+E").
    key_shortcuts: Option<SharedString>,
    is_disabled: bool,
    /// Drawn on the media stage (dark in both themes) with the dark theme's colours.
    is_on_media_stage: bool,
    /// The host's handle, to move focus here; otherwise one kept while it is drawn.
    focus_handle: Option<FocusHandle>,
    /// The icon's colour at rest and under the pointer, for a key that says a state by its ink
    /// (a call going on, in `call-banner.icon`).
    icon_tint: Option<Hsla>,
    /// A filled pebble's own colours (a call control, a friend row's action).
    colours: Option<IconButtonColours>,
    /// Drawn over the icon (the strike across a muted microphone).
    overlay: Option<gpui::AnyElement>,
    /// A name tests find it by.
    debug_selector: Option<&'static str>,
    /// The tooltip, when it says more than the accessible name (a toggle's next action).
    tooltip: Option<SharedString>,
    /// For the pointer only: no Tab stop, as it repeats a control beside it.
    is_pointer_only: bool,
    /// A round standing on its lip (the chrome's keys), apricot while `Some(true)`.
    round: Option<bool>,
    /// With `round`: its outline, a circle (the chrome's keys) or the pebble (a close cross).
    raised_shape: RaisedShape,
    /// With `round`: the lip's own colour (the voice panel's hang up stands on a red lip).
    lip_colour: Option<Hsla>,
    /// Its outline without a lip: the pebble, or a circle (the message hover bar's actions).
    flat_shape: RaisedShape,
    on_click: Option<ActivationHandler>,
    /// Instead of `on_click`, for a host that tells a key from a click, or counts clicks.
    on_click_event: Option<ClickEventHandler>,
}

/// The outline of an icon button standing on its lip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RaisedShape {
    Circle,
    Pebble,
}

/// A filled icon button's fill and icon, at rest and under the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IconButtonColours {
    pub fill: Hsla,
    pub fill_hover: Hsla,
    pub icon: Hsla,
    pub icon_hover: Hsla,
}

/// Header, hover bar and user card buttons are 32 px with 20 px icons (DESIGN.md §6.2).
const DEFAULT_ICON_BUTTON_SIZE: f32 = COMPONENT_BUTTON_HEIGHT_SMALL;
const DEFAULT_ICON_BUTTON_ICON_SIZE: f32 = crate::theme::tokens::COMPONENT_TEXT_FIELD_ICON_SIZE;

impl IconButton {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, icon: IconName, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            size: DEFAULT_ICON_BUTTON_SIZE,
            icon_size: DEFAULT_ICON_BUTTON_ICON_SIZE,
            tone: IconButtonTone::Standard,
            toggled: None,
            expanded: None,
            key_shortcuts: None,
            is_disabled: false,
            is_on_media_stage: false,
            focus_handle: None,
            icon_tint: None,
            colours: None,
            overlay: None,
            debug_selector: None,
            tooltip: None,
            is_pointer_only: false,
            round: None,
            raised_shape: RaisedShape::Circle,
            lip_colour: None,
            flat_shape: RaisedShape::Pebble,
            on_click: None,
            on_click_event: None,
        }
    }

    /// A flat circle instead of the pebble, without a lip (the message hover bar's actions).
    #[must_use]
    pub fn circle(mut self) -> Self {
        self.flat_shape = RaisedShape::Circle;
        self
    }

    /// The close cross every surface uses (owner, 2026-12-08): a pebble standing on its lip,
    /// in the header rounds' colours.
    #[must_use]
    pub fn close(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            round: Some(false),
            raised_shape: RaisedShape::Pebble,
            ..Self::new(id, IconName::X, label)
        }
    }

    /// A round on its lip, as the header, user card and voice panel keys are (owner's mockup,
    /// 2026-12-07); apricot on its deeper lip while `is_on` (its panel open). `colours` still
    /// wins for the fill and icon (Disconnect's soft red).
    #[must_use]
    pub fn round(mut self, is_on: bool) -> Self {
        self.round = Some(is_on);
        self
    }

    /// A pebble standing on its lip, its uneven corners kept (the voice panel's keys, owner's
    /// mockup 2026-12-08); apricot while `is_on`.
    #[must_use]
    pub fn raised_pebble(mut self, is_on: bool) -> Self {
        self.round = Some(is_on);
        self.raised_shape = RaisedShape::Pebble;
        self
    }

    /// A raised key's lip in the host's colour, beside `colours`.
    #[must_use]
    pub fn lip(mut self, colour: Hsla) -> Self {
        self.lip_colour = Some(colour);
        self
    }

    /// A filled pebble in the host's own colours instead of the quiet wash.
    #[must_use]
    pub fn colours(mut self, colours: IconButtonColours) -> Self {
        self.colours = Some(colours);
        self
    }

    /// Something drawn over the icon, inside the button.
    #[must_use]
    pub fn overlay(mut self, overlay: impl IntoElement) -> Self {
        self.overlay = Some(overlay.into_any_element());
        self
    }

    /// Leaves it out of the Tab order: it repeats a control beside it for the pointer.
    #[must_use]
    pub fn pointer_only(mut self) -> Self {
        self.is_pointer_only = true;
        self
    }

    /// A tooltip other than the accessible name.
    #[must_use]
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    #[must_use]
    pub fn debug_selector(mut self, selector: &'static str) -> Self {
        self.debug_selector = Some(selector);
        self
    }

    /// The icon in `tint` instead of the text colours.
    #[must_use]
    pub fn icon_tint(mut self, tint: Hsla) -> Self {
        self.icon_tint = Some(tint);
        self
    }

    /// On the media stage (a video, the picture viewer): the dark theme's colours in both
    /// themes, as `color.media.*` are, so the icon and its focus ring show on the dark room.
    #[must_use]
    pub fn on_media_stage(mut self) -> Self {
        self.is_on_media_stage = true;
        self
    }

    /// The host's sizes, from its own tokens.
    #[must_use]
    pub fn sizes(mut self, button_size: f32, icon_size: f32) -> Self {
        self.size = button_size;
        self.icon_size = icon_size;
        self
    }

    #[must_use]
    pub fn tone(mut self, tone: IconButtonTone) -> Self {
        self.tone = tone;
        self
    }

    /// Makes it a toggle button (mute, deafen) showing whether it is on.
    #[must_use]
    pub fn toggled(mut self, is_on: bool) -> Self {
        self.toggled = Some(is_on);
        self
    }

    #[must_use]
    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    /// Makes it a menu button, telling screen readers whether its menu is open.
    #[must_use]
    pub fn expanded(mut self, is_open: bool) -> Self {
        self.expanded = Some(is_open);
        self
    }

    #[must_use]
    pub fn key_shortcuts(mut self, key_shortcuts: impl Into<SharedString>) -> Self {
        self.key_shortcuts = Some(key_shortcuts.into());
        self
    }

    #[must_use]
    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Arc::new(handler));
        self
    }

    /// Like `on_click`, given the click: whether a key pressed it, its count and modifiers.
    #[must_use]
    pub fn on_click_event(
        mut self,
        handler: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click_event = Some(Arc::new(handler));
        self
    }

    /// A handle the host focuses itself (a tab stop, as the remembered one is).
    #[must_use]
    pub fn track_focus(mut self, focus_handle: &FocusHandle) -> Self {
        self.focus_handle = Some(focus_handle.clone());
        self
    }
}

impl IconButton {
    /// Round for a circle, raised (`round`) or flat (`circle`); otherwise the uneven pebble.
    fn corners(&self) -> Corners<f32> {
        let shape = if self.round.is_some() {
            self.raised_shape
        } else {
            self.flat_shape
        };
        if shape == RaisedShape::Circle {
            let radius = self.size / 2.0;
            Corners {
                top_left: radius,
                top_right: radius,
                bottom_right: radius,
                bottom_left: radius,
            }
        } else {
            pebble_corners(self.size)
        }
    }

    /// The fill and icon colours the button eases towards.
    fn target_colours(&self, tokens: &ThemeTokens, is_hovered: bool) -> (Hsla, Hsla) {
        let is_on = self.toggled == Some(true);
        let hover_fill = color(tokens.component_icon_button_background_hover);
        let fill = if let Some(colours) = self.colours {
            if is_hovered {
                colours.fill_hover
            } else {
                colours.fill
            }
        } else if let Some(is_round_on) = self.round {
            color(match (is_round_on, is_hovered) {
                (true, false) => tokens.component_chat_header_round_on_background,
                (true, true) => tokens.component_chat_header_round_on_background_hover,
                (false, false) => tokens.component_chat_header_round_background,
                (false, true) => tokens.component_chat_header_round_background_hover,
            })
        } else if is_on {
            color(tokens.color_state_selected)
        } else if is_hovered {
            hover_fill
        } else {
            Hsla {
                a: 0.0,
                ..hover_fill
            }
        };
        let icon = self
            .icon_tint
            .or_else(|| {
                self.colours.map(|colours| {
                    if is_hovered {
                        colours.icon_hover
                    } else {
                        colours.icon
                    }
                })
            })
            .or_else(|| {
                self.round.map(|is_round_on| {
                    color(match (is_round_on, is_hovered) {
                        (true, _) => tokens.component_chat_header_round_on_icon,
                        (false, false) => tokens.component_chat_header_round_icon,
                        (false, true) => tokens.component_chat_header_round_icon_hover,
                    })
                })
            })
            .unwrap_or_else(|| match (self.tone, is_hovered || is_on) {
                (IconButtonTone::Danger, true) => color(tokens.color_text_danger),
                (IconButtonTone::Standard, true) => color(tokens.component_icon_button_icon_hover),
                (_, false) => color(tokens.color_text_secondary),
            });
        (fill, icon)
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = if self.is_on_media_stage {
            &DARK_THEME
        } else {
            theme(cx)
        };
        let focus_handle = self
            .focus_handle
            .clone()
            .unwrap_or_else(|| remembered_focus_handle(&self.id, window, cx));
        let pointer = PointerState::remembered(&self.id, window, cx);
        let (is_hovered, is_pressed) = pointer.read(self.is_disabled, cx);
        let (target_fill, target_icon) = self.target_colours(tokens, is_hovered);
        let fill = colour_transition(child_id(&self.id, "background"), target_fill, window, cx);
        let icon_tint = colour_transition(child_id(&self.id, "icon"), target_icon, window, cx);
        let is_ring_shown = !self.is_pointer_only && is_focus_visible(&focus_handle, window);
        let label = self.tooltip.clone().unwrap_or_else(|| self.label.clone());
        let is_disabled = self.is_disabled;
        let corners = self.corners();
        let on_click = self.on_click;
        let on_click_event = self.on_click_event;
        let lift = lift(&self.id, false, is_pressed, window, cx);
        let icon_wake = icon_wake(&self.id, is_hovered, is_pressed, window, cx);
        // A round sinks onto a thinner lip when pressed, its lower edge staying put.
        let round_lip = self.round.map(|is_round_on| {
            let lip = self.lip_colour.unwrap_or_else(|| {
                color(if is_round_on {
                    tokens.component_chat_header_round_on_lip
                } else {
                    tokens.component_chat_header_round_lip
                })
            });
            let pressed = (-lift).max(0.0);
            let height = COMPONENT_CHAT_HEADER_ROUND_LIP_HEIGHT
                - (COMPONENT_CHAT_HEADER_ROUND_LIP_HEIGHT
                    - COMPONENT_CHAT_HEADER_ROUND_LIP_HEIGHT_PRESSED)
                    * pressed;
            (lip, height)
        });

        let button = div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.label)
            .when_some(self.toggled, |button, is_on| {
                button.aria_toggled(if is_on { Toggled::True } else { Toggled::False })
            })
            .when_some(self.expanded, |button, is_open| {
                button.aria_expanded(is_open)
            })
            .when_some(self.key_shortcuts, |button, shortcuts| {
                button.aria_keyshortcuts(shortcuts)
            })
            .when(!self.is_pointer_only, |button| {
                button.track_focus(&focus_handle)
            })
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(length(self.size))
            .rounded_tl(length(corners.top_left))
            .rounded_tr(length(corners.top_right))
            .rounded_br(length(corners.bottom_right))
            .rounded_bl(length(corners.bottom_left))
            .bg(fill)
            .when(is_disabled, |button| {
                button.opacity(COMPONENT_BUTTON_DISABLED_OPACITY)
            })
            .map(|button| match round_lip {
                Some((lip, height)) => button
                    .top(length(COMPONENT_CHAT_HEADER_ROUND_LIP_HEIGHT - height))
                    .shadow(lip_shadow(lip, height, window.rem_size())),
                None => button.top(length(MOTION_PRESS_OFFSET * (-lift).max(0.0))),
            })
            .when(!is_disabled, gpui::Styled::cursor_pointer)
            .tooltip(move |_, cx| Tooltip::view(label.clone(), cx))
            .tooltip_show_delay(Tooltip::show_delay())
            .on_click(move |event, window, cx| {
                if is_disabled {
                    return;
                }
                if let Some(on_click_event) = on_click_event.as_ref() {
                    play_interface_sound(InterfaceSound::Press, cx);
                    on_click_event(event, window, cx);
                } else if let Some(on_click) = on_click.as_ref() {
                    play_interface_sound(InterfaceSound::Press, cx);
                    on_click(window, cx);
                }
            })
            .child(icon(self.icon, self.icon_size, icon_tint).with_transformation(icon_wake))
            .when_some(self.overlay, gpui::ParentElement::child)
            .when_some(self.debug_selector, |button, selector| {
                button.debug_selector(move || selector.to_owned())
            })
            .when(is_ring_shown, |button| {
                button.child(focus_ring_around(corners, color(tokens.color_focus)))
            });
        pointer.track(button, false)
    }
}

/// The icon waking up under the pointer: it grows and turns on a spring that passes its mark
/// once, then settles back; held down, it squeezes and springs back on release. Still under
/// reduced motion.
pub(crate) fn icon_wake(
    id: &ElementId,
    is_hovered: bool,
    is_pressed: bool,
    window: &mut Window,
    cx: &mut App,
) -> Transformation {
    let target = match (cx.reduce_motion(), is_pressed, is_hovered) {
        (true, _, _) | (false, false, false) => 0.0_f32,
        (false, true, _) => -1.0,
        (false, false, true) => 1.0,
    };
    let awake = spring(
        child_id(id, "icon-awake"),
        target,
        Spring::new(animation_duration(
            COMPONENT_ICON_BUTTON_ICON_SPRING_RESPONSE,
            cx,
        ))
        .with_damping(COMPONENT_ICON_BUTTON_ICON_SPRING_DAMPING),
        window,
        cx,
    );
    let grown = awake.max(0.0);
    let squeezed = (-awake).max(0.0);
    let scale = 1.0 + (COMPONENT_ICON_BUTTON_ICON_HOVER_SCALE - 1.0) * grown
        - (1.0 - COMPONENT_ICON_BUTTON_ICON_PRESSED_SCALE) * squeezed;
    Transformation::rotate(radians(
        COMPONENT_ICON_BUTTON_ICON_HOVER_ROTATION.to_radians() * grown,
    ))
    .with_scaling(size(scale, scale))
}

/// An icon button's corners: a slightly uneven pebble rather than a circle.
pub(crate) fn pebble_corners(button_size: f32) -> Corners<f32> {
    Corners {
        top_left: button_size * COMPONENT_ICON_BUTTON_RADIUS_TOP_LEFT,
        top_right: button_size * COMPONENT_ICON_BUTTON_RADIUS_TOP_RIGHT,
        bottom_right: button_size * COMPONENT_ICON_BUTTON_RADIUS_BOTTOM_RIGHT,
        bottom_left: button_size * COMPONENT_ICON_BUTTON_RADIUS_BOTTOM_LEFT,
    }
}

debug_without_callbacks!(Button, id, label);
debug_without_callbacks!(IconButton, id, label);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::tokens::{DARK_THEME, LIGHT_THEME};

    #[test]
    fn a_disabled_filled_button_takes_the_wash_not_a_dimmed_fill() {
        for tokens in [&DARK_THEME, &LIGHT_THEME] {
            for variant in [
                ButtonVariant::Primary,
                ButtonVariant::Secondary,
                ButtonVariant::Danger,
            ] {
                let colours = button_colours(variant, true, tokens);
                assert_eq!(
                    colours.rest,
                    color(tokens.component_button_disabled_background)
                );
                assert_eq!(colours.hover, colours.rest, "no hover while disabled");
                assert_eq!(colours.label, color(tokens.component_button_disabled_text));
            }
        }
    }

    #[test]
    fn primary_warms_under_the_pointer_and_deepens_when_pressed() {
        let colours = button_colours(ButtonVariant::Primary, false, &DARK_THEME);
        assert_eq!(
            colours.rest,
            color(DARK_THEME.component_button_primary_background)
        );
        assert_eq!(
            colours.hover,
            color(DARK_THEME.component_button_primary_background_hover)
        );
        assert_eq!(
            colours.pressed,
            color(DARK_THEME.component_button_primary_background_pressed)
        );
    }

    #[test]
    fn a_ghost_button_fills_only_under_the_pointer() {
        let colours = button_colours(ButtonVariant::Ghost, false, &LIGHT_THEME);
        assert!(colours.rest.a.abs() < f32::EPSILON);
        assert_eq!(
            colours.hover,
            color(LIGHT_THEME.component_icon_button_background_hover)
        );
        assert_eq!(colours.label, color(LIGHT_THEME.color_text_normal));
        assert_eq!(
            colours.label_hover,
            color(LIGHT_THEME.component_icon_button_icon_hover),
            "the accent under the pointer"
        );
    }
}
