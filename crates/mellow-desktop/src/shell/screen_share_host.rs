//! Sharing your screen from the voice panel (`VoicePanel.svelte`'s dock,
//! `ScreenSoundHelpDialog.svelte`, ADR-0037, ADR-0054, voice panel v2 of 2026-12-08): one pill in
//! the dock starts the share; while live it turns apricot, a red dot beating in it and a slow
//! light sweeping it, and opens the share's menu (what is shared, its quality, its sound, Stop),
//! whose rows lead to their choices on pages of their own. A right-click, Shift+F10 or the Menu
//! key on the pill opens the same menu before sharing. The problem shows in a compact line, with
//! System Settings at hand when macOS refused the recording. The in-app picker (macOS, X11, and
//! Windows) is a dialog of its own: tabs for screens and windows on a dotted track, the sources on
//! a sheet filling their row, one click to choose, a double click or the primary button to share,
//! and the quality and sound as chips at its foot. On Wayland the desktop's own dialog is the
//! picker, and the panel waits for it.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Bounds, BoxShadow, ClickEvent,
    Context, DismissEvent, ElementId, Entity, FocusHandle, Hsla, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Render,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity,
    Window, canvas, div, fill, linear_color_stop, linear_gradient, point,
    prelude::FluentBuilder as _, px, relative, size,
};
use gpui_base::motion::{Spring, spring};
use mellow_client_core::interface_sounds::InterfaceSound;
use mellow_media::{ScreenPicker, ScreenSourceKind};
use mellow_protocol::{VideoCodec, VoiceVideoRefusal};

use super::DuskShell;
use crate::components::{
    Button, ButtonVariant, ContextMenu, IconButton, MenuAlignment, MenuEntry, MenuItem, MenuOrigin,
    ModalDialog, ModalDialogEvent, bounds_recorder, child_id, easing, focus_ring, icon,
    inset_focus_ring, is_context_menu_keystroke, is_focus_visible, lip_shadow, menu_origin_beside,
    pebble_corners, remembered_bounds, remembered_focus_handle, remembered_hover, with_type,
};
use crate::i18n::{Strings, strings};
use crate::interface_sounds::play_interface_sound;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_CHAT_HEADER_ROUND_LIP_HEIGHT, COMPONENT_CONTEXT_MENU_ITEM_ICON_SIZE,
    COMPONENT_CONTEXT_MENU_ITEM_PADDING_INLINE, COMPONENT_ICON_BUTTON_ICON_SPRING_DAMPING,
    COMPONENT_ICON_BUTTON_ICON_SPRING_RESPONSE, COMPONENT_SCREEN_PICKER_BAR_HEIGHT,
    COMPONENT_SCREEN_PICKER_CHECK_ICON_SIZE, COMPONENT_SCREEN_PICKER_CHECK_INSET,
    COMPONENT_SCREEN_PICKER_CHECK_LIP_HEIGHT, COMPONENT_SCREEN_PICKER_CHECK_SIZE,
    COMPONENT_SCREEN_PICKER_CHIP_GAP, COMPONENT_SCREEN_PICKER_CHIP_HEIGHT,
    COMPONENT_SCREEN_PICKER_CHIP_ICON_SIZE, COMPONENT_SCREEN_PICKER_CHIP_PADDING_END,
    COMPONENT_SCREEN_PICKER_CHIP_PADDING_START, COMPONENT_SCREEN_PICKER_COUNT_HEIGHT,
    COMPONENT_SCREEN_PICKER_COUNT_PADDING_INLINE, COMPONENT_SCREEN_PICKER_FOOT_GAP,
    COMPONENT_SCREEN_PICKER_GAP, COMPONENT_SCREEN_PICKER_HEAD_GAP,
    COMPONENT_SCREEN_PICKER_HEAD_ICON_GLYPH_SIZE, COMPONENT_SCREEN_PICKER_HEAD_ICON_SIZE,
    COMPONENT_SCREEN_PICKER_KNOB_RING_WIDTH, COMPONENT_SCREEN_PICKER_KNOB_SIZE,
    COMPONENT_SCREEN_PICKER_LIST_MAX_HEIGHT, COMPONENT_SCREEN_PICKER_SCREEN_COLUMNS,
    COMPONENT_SCREEN_PICKER_SHEET_GAP, COMPONENT_SCREEN_PICKER_SHEET_PADDING,
    COMPONENT_SCREEN_PICKER_SHEET_RADIUS, COMPONENT_SCREEN_PICKER_SOURCE_GAP,
    COMPONENT_SCREEN_PICKER_SOURCE_LIFT, COMPONENT_SCREEN_PICKER_SOURCE_PADDING,
    COMPONENT_SCREEN_PICKER_SOURCE_RADIUS, COMPONENT_SCREEN_PICKER_SOURCE_RING_WIDTH,
    COMPONENT_SCREEN_PICKER_TAB_GAP, COMPONENT_SCREEN_PICKER_TAB_HEIGHT,
    COMPONENT_SCREEN_PICKER_THUMBNAIL_ASPECT_RATIO, COMPONENT_SCREEN_PICKER_THUMBNAIL_ICON_SIZE,
    COMPONENT_SCREEN_PICKER_THUMBNAIL_RADIUS, COMPONENT_SCREEN_PICKER_TRACK_DOT_SIZE,
    COMPONENT_SCREEN_PICKER_TRACK_DOT_SPACING, COMPONENT_SCREEN_PICKER_TRACK_HEIGHT,
    COMPONENT_SCREEN_PICKER_TRACK_INSET, COMPONENT_SCREEN_PICKER_WINDOW_COLUMNS,
    COMPONENT_USER_PANEL_BUTTON_SIZE, COMPONENT_VOICE_PANEL_BEAT_DURATION,
    COMPONENT_VOICE_PANEL_BEAT_OUTLINE_OPACITY, COMPONENT_VOICE_PANEL_BEAT_OUTLINE_WIDTH,
    COMPONENT_VOICE_PANEL_BEAT_RING_SCALE, COMPONENT_VOICE_PANEL_BEAT_RING_WIDTH,
    COMPONENT_VOICE_PANEL_BEAT_SIZE, COMPONENT_VOICE_PANEL_CARET_SIZE,
    COMPONENT_VOICE_PANEL_CHIP_OPACITY, COMPONENT_VOICE_PANEL_CHIP_PADDING_INLINE,
    COMPONENT_VOICE_PANEL_PILL_GAP, COMPONENT_VOICE_PANEL_PILL_HEIGHT,
    COMPONENT_VOICE_PANEL_PILL_ICON_SIZE, COMPONENT_VOICE_PANEL_PILL_LIVE_HALO_WIDTH,
    COMPONENT_VOICE_PANEL_PILL_PADDING_BLOCK, COMPONENT_VOICE_PANEL_PILL_PADDING_INLINE,
    COMPONENT_VOICE_PANEL_SIGNAL_ICON_SIZE, COMPONENT_VOICE_PANEL_SWEEP_DURATION,
    COMPONENT_VOICE_PANEL_SWEEP_WIDTH, MOTION_EASING_ENTER, SPACE_2XS, SPACE_3XS, SPACE_XS,
    TYPE_BADGE, TYPE_BODY, TYPE_BODY_SM, TYPE_BUTTON, TYPE_HEADING_LG, TYPE_USER_PANEL_NAME,
};
use crate::theme::{animation_duration, color, length, theme, token_pixel_scale};
use crate::voice::screen_share::{
    SCREEN_SHARE_QUALITIES, ScreenSharePhase, ScreenShareProblem, ScreenSourceCard,
    ScreenSourceListing, SharedSound, screen_share_quality_label,
};
use crate::voice::video_view::{VideoFit, video_view};
use crate::voice::{Voice, change_voice_settings};

/// macOS's Screen & System Audio Recording pane.
const SCREEN_RECORDING_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

/// The beat's ring and the pill's sweep are slow and soft: 30 frames a second is plenty.
const LIVE_ANIMATION_FRAMES_PER_SECOND: f32 = 30.0;

/// The share of the sweep's period it takes to cross the pill; it rests the rest of the time
/// (`mw-share-sweep`'s 55 %).
const SWEEP_PASS_SHARE: f32 = 0.55;

/// Where the sweep's band starts and ends, as shares of the pill's width (off both edges).
const SWEEP_START: f32 = -0.3;
const SWEEP_END: f32 = 1.1;

/// The ring's opacity as it leaves the dot (`mw-beat-ring`'s first keyframe).
const BEAT_RING_START_OPACITY: f32 = 0.9;

pub(super) struct ScreenShareHost {
    options_menu: Option<(Entity<ContextMenu>, Subscription)>,
    camera_menu: Option<(Entity<ContextMenu>, Subscription)>,
    picker: Option<(Entity<ModalDialog>, Subscription)>,
    sound_help: Option<(Entity<ModalDialog>, Subscription)>,
    /// The dock's place in the window: the share's and the camera's menus open over it.
    row_bounds: Entity<Option<Bounds<Pixels>>>,
    share_focus: FocusHandle,
}

impl ScreenShareHost {
    pub(super) fn new(cx: &mut Context<DuskShell>) -> Self {
        Self {
            options_menu: None,
            camera_menu: None,
            picker: None,
            sound_help: None,
            row_bounds: cx.new(|_| None),
            share_focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// A menu or dialog of the share holds focus.
    pub(super) fn is_open(&self) -> bool {
        self.options_menu.is_some()
            || self.camera_menu.is_some()
            || self.picker.is_some()
            || self.sound_help.is_some()
    }

    /// Records the dock's place, for the menus opening over it.
    pub(super) fn dock_bounds_recorder(&self) -> impl IntoElement {
        bounds_recorder(self.row_bounds.clone())
    }
}

/// A page of the share's menu: its rows, or the choices one of them leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SharePage {
    Main,
    Quality,
    Sound,
}

/// Where the share's menu opened, so its pages open there again.
#[derive(Clone)]
pub(super) struct ShareMenuPlace {
    origin: MenuOrigin,
    opener: Option<FocusHandle>,
    /// From the picker's chips: over the dialog, a choice closes it, no way back to the rows.
    is_from_picker: bool,
}

/// The problem in words (`strings.screenShare.problems`, and the desktop's own).
pub(super) fn screen_share_problem_sentence(
    strings: Strings,
    problem: ScreenShareProblem,
) -> &'static str {
    let desktop = strings.desktop();
    let problems = strings.screen_share().problems();
    match problem {
        ScreenShareProblem::PermissionDenied => desktop.screen_share_permission_denied(),
        ScreenShareProblem::Unavailable => desktop.screen_share_unavailable(),
        ScreenShareProblem::SourceGone => desktop.screen_share_source_gone(),
        ScreenShareProblem::CouldNotStart => desktop.screen_share_failed(),
        ScreenShareProblem::CaptureFailed => desktop.screen_share_capture_failed(),
        ScreenShareProblem::Refused(VoiceVideoRefusal::MissingPermissions) => {
            problems.missing_permissions()
        }
        ScreenShareProblem::Refused(VoiceVideoRefusal::TooManyCameras) => {
            problems.too_many_cameras()
        }
        ScreenShareProblem::Refused(VoiceVideoRefusal::VideoUnavailable) => {
            problems.video_unavailable()
        }
        ScreenShareProblem::StoppedByServer => problems.stopped(),
    }
}

/// The "Shared sound" row's value: what the running share sends, or what the next one will.
fn sound_value(strings: Strings, is_on: bool, sound: &SharedSound, is_sound_on: bool) -> String {
    let words = strings.screen_share();
    if !is_on {
        return if is_sound_on {
            words.sound_from_screen()
        } else {
            words.no_sound()
        }
        .to_owned();
    }
    match sound {
        SharedSound::FromSource => words.sound_from_screen().to_owned(),
        SharedSound::Application(name) => name.clone(),
        SharedSound::Off
        | SharedSound::NotAvailableOnWayland
        | SharedSound::NotAvailableOnThisSystem => words.no_sound().to_owned(),
    }
}

/// Why the running share has no sound, when the system is the reason: under the sound row.
fn sound_tip(strings: Strings, is_on: bool, sound: &SharedSound) -> Option<&'static str> {
    let desktop = strings.desktop();
    match sound {
        SharedSound::NotAvailableOnWayland if is_on => {
            Some(desktop.screen_share_no_sound_on_wayland())
        }
        SharedSound::NotAvailableOnThisSystem if is_on => {
            Some(desktop.screen_share_no_sound_on_this_system())
        }
        _ => None,
    }
}

/// A display has no title on macOS: the picker names it by its place among the displays.
fn card_name(strings: Strings, card: &ScreenSourceCard, display_number: usize) -> String {
    if !card.title.is_empty() {
        return card.title.clone();
    }
    match card.kind {
        ScreenSourceKind::Display => strings
            .desktop()
            .screen_picker_screen_name(i64::try_from(display_number).unwrap_or(i64::MAX)),
        ScreenSourceKind::Window => card.application_name.clone().unwrap_or_default(),
    }
}

/// The red dot that beats while the screen is shared, emitting a ring that grows and fades
/// (`.mw-beat`); still under reduced motion.
pub(super) fn beat_dot(id: &'static str, window: &Window, cx: &App) -> AnyElement {
    let tokens = theme(cx);
    let beat = color(tokens.component_voice_panel_beat);
    let outline = color(tokens.component_voice_panel_beat_outline)
        .opacity(COMPONENT_VOICE_PANEL_BEAT_OUTLINE_OPACITY);
    let rem_size = window.rem_size();
    let dot = div()
        .relative()
        .flex_none()
        .size(length(COMPONENT_VOICE_PANEL_BEAT_SIZE))
        .rounded_full()
        .bg(beat)
        .shadow(vec![BoxShadow {
            color: outline,
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(0.0),
            spread_radius: length(COMPONENT_VOICE_PANEL_BEAT_OUTLINE_WIDTH).to_pixels(rem_size),
            inset: false,
        }]);
    if cx.reduce_motion() {
        return dot.into_any_element();
    }
    let start_size = COMPONENT_VOICE_PANEL_BEAT_SIZE + 2.0 * COMPONENT_VOICE_PANEL_BEAT_RING_WIDTH;
    let ring = div()
        .absolute()
        .rounded_full()
        .border(length(COMPONENT_VOICE_PANEL_BEAT_RING_WIDTH))
        .border_color(beat)
        .with_animation(
            id,
            Animation::new(Duration::from_millis(COMPONENT_VOICE_PANEL_BEAT_DURATION.0))
                .repeat()
                .with_max_fps(LIVE_ANIMATION_FRAMES_PER_SECOND)
                .with_easing(|progress| easing(MOTION_EASING_ENTER).sample(progress)),
            move |ring, progress| {
                let ring_size =
                    start_size * (1.0 + (COMPONENT_VOICE_PANEL_BEAT_RING_SCALE - 1.0) * progress);
                let offset = (COMPONENT_VOICE_PANEL_BEAT_SIZE - ring_size) / 2.0;
                ring.size(length(ring_size))
                    .left(length(offset))
                    .top(length(offset))
                    .opacity(BEAT_RING_START_OPACITY * (1.0 - progress))
            },
        );
    dot.child(ring).into_any_element()
}

/// The slow light crossing the live pill every few seconds (`.mw-share-sweep`), clipped to the
/// pill; nothing under reduced motion.
fn share_sweep(cx: &App) -> Option<AnyElement> {
    if cx.reduce_motion() {
        return None;
    }
    let light = color(theme(cx).component_voice_panel_sweep);
    let clear = Hsla { a: 0.0, ..light };
    let half = |from: Hsla, to: Hsla| {
        div().flex_1().h_full().bg(linear_gradient(
            90.0,
            linear_color_stop(from, 0.0),
            linear_color_stop(to, 1.0),
        ))
    };
    let band = div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(length(COMPONENT_VOICE_PANEL_SWEEP_WIDTH))
        .flex()
        .child(half(clear, light))
        .child(half(light, clear))
        .with_animation(
            "voice-share-sweep",
            Animation::new(Duration::from_millis(
                COMPONENT_VOICE_PANEL_SWEEP_DURATION.0,
            ))
            .repeat()
            .with_max_fps(LIVE_ANIMATION_FRAMES_PER_SECOND),
            |band, progress| {
                let pass =
                    easing(MOTION_EASING_ENTER).sample((progress / SWEEP_PASS_SHARE).min(1.0));
                band.left(relative(SWEEP_START + (SWEEP_END - SWEEP_START) * pass))
            },
        );
    Some(
        // Between the pill's round ends: GPUI clips to a rectangle, so a clip as wide as the pill
        // would let the light pass over its ends.
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(length(COMPONENT_VOICE_PANEL_PILL_HEIGHT / 2.0))
            .right(length(COMPONENT_VOICE_PANEL_PILL_HEIGHT / 2.0))
            .overflow_hidden()
            .child(band)
            .into_any_element(),
    )
}

/// The share menu's heading while live: the beating dot and "Your screen".
fn share_menu_header(window: &mut Window, cx: &mut App) -> AnyElement {
    let tokens = theme(cx);
    with_type(div(), TYPE_USER_PANEL_NAME)
        .flex()
        .items_center()
        .gap(length(SPACE_XS))
        .px(length(COMPONENT_CONTEXT_MENU_ITEM_PADDING_INLINE))
        .pt(length(SPACE_2XS))
        .pb(length(SPACE_XS))
        .text_color(color(tokens.component_context_menu_item_text))
        // In an icon's box, so the dot lines up with the rows' icons under it.
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(length(COMPONENT_CONTEXT_MENU_ITEM_ICON_SIZE))
                .child(beat_dot("share-menu-beat", window, cx)),
        )
        .child(strings(cx).screen_share().your_screen())
        .into_any_element()
}

/// Opens the share's menu at `page` once the menu that chose it has closed.
fn reopen_share_menu(
    shell: WeakEntity<DuskShell>,
    page: SharePage,
    place: ShareMenuPlace,
) -> impl Fn(&mut Window, &mut App) + 'static {
    move |window, cx| {
        let shell = shell.clone();
        let place = place.clone();
        window.defer(cx, move |window, cx| {
            let _ = shell.update(cx, |shell, cx| {
                shell.open_share_menu(page, Some(place), window, cx);
            });
        });
    }
}

impl DuskShell {
    /// The share pill in the dock: "Share your screen", or apricot and live while sharing.
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    pub(super) fn render_share_pill(
        &mut self,
        voice_entity: &Entity<Voice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let voice = voice_entity.read(cx);
        let phase = voice.screen_share_phase();
        if !voice.can_share_screen() && phase == ScreenSharePhase::Off {
            return None;
        }
        let strings = strings(cx);
        let tokens = theme(cx);
        let is_on = phase == ScreenSharePhase::On;
        let is_starting = phase == ScreenSharePhase::Starting;
        let quality_label = screen_share_quality_label(Voice::screen_share_quality(cx));
        let id = ElementId::from("voice-screen-share");
        let hover = remembered_hover(&id, window, cx);
        let is_hovered = *hover.read(cx) && !is_starting;
        let is_ring_shown = is_focus_visible(&self.screen_share.share_focus, window);
        let (fill_token, ink_token, lip_token) = match (is_on, is_hovered) {
            (true, false) => (
                tokens.component_voice_panel_pill_live_background,
                tokens.component_voice_panel_pill_live_text,
                tokens.component_voice_panel_pill_live_lip,
            ),
            (true, true) => (
                tokens.component_voice_panel_pill_live_background_hover,
                tokens.component_voice_panel_pill_live_text,
                tokens.component_voice_panel_pill_live_lip,
            ),
            (false, false) => (
                tokens.component_voice_panel_pill_background,
                tokens.component_voice_panel_pill_text,
                tokens.component_voice_panel_pill_lip,
            ),
            (false, true) => (
                tokens.component_voice_panel_pill_background_hover,
                tokens.component_voice_panel_pill_text,
                tokens.component_voice_panel_pill_lip,
            ),
        };
        let ink = color(ink_token);
        let rem_size = window.rem_size();
        let mut shadows = lip_shadow(
            color(lip_token),
            COMPONENT_CHAT_HEADER_ROUND_LIP_HEIGHT,
            rem_size,
        );
        if is_on {
            shadows.push(BoxShadow {
                color: color(tokens.component_voice_panel_pill_live_halo),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(0.0),
                spread_radius: length(COMPONENT_VOICE_PANEL_PILL_LIVE_HALO_WIDTH)
                    .to_pixels(rem_size),
                inset: false,
            });
        }
        let accessible_label: SharedString = if is_on {
            strings.screen_share().live_pill_label(quality_label).into()
        } else if is_starting {
            strings.desktop().screen_share_starting().into()
        } else {
            strings.screen_share().share().into()
        };
        let radius = COMPONENT_VOICE_PANEL_PILL_HEIGHT / 2.0;
        // The words wrap inside the pill rather than being cut, its side padding kept.
        let words = |text: SharedString| div().min_w_0().text_center().child(text);
        let pill = with_type(div(), TYPE_BUTTON)
            .id(id)
            .debug_selector(|| "voice-screen-share-button".into())
            .role(Role::Button)
            .aria_label(accessible_label)
            .when(is_on, |pill| {
                pill.aria_expanded(self.screen_share.options_menu.is_some())
            })
            .track_focus(&self.screen_share.share_focus)
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_center()
            .gap(length(COMPONENT_VOICE_PANEL_PILL_GAP))
            .min_h(length(COMPONENT_VOICE_PANEL_PILL_HEIGHT))
            .px(length(COMPONENT_VOICE_PANEL_PILL_PADDING_INLINE))
            .py(length(COMPONENT_VOICE_PANEL_PILL_PADDING_BLOCK))
            .rounded(length(radius))
            .bg(color(fill_token))
            .shadow(shadows)
            .text_color(ink)
            .when(!is_starting, gpui::Styled::cursor_pointer)
            .on_hover(move |is_hovered, _, cx| {
                hover.update(cx, |remembered, cx| {
                    *remembered = *is_hovered;
                    cx.notify();
                });
            })
            .on_click(cx.listener(|shell, _: &ClickEvent, window, cx| {
                shell.press_share_pill(window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                // Over the dock, as from a click: the same place whatever opened it.
                cx.listener(|shell, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    shell.open_share_menu(SharePage::Main, None, window, cx);
                }),
            )
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                if is_context_menu_keystroke(&event.keystroke) {
                    cx.stop_propagation();
                    shell.open_share_menu(SharePage::Main, None, window, cx);
                }
            }))
            .map(|pill| {
                if is_on {
                    pill.children(share_sweep(cx))
                        .child(
                            div()
                                .debug_selector(|| "voice-screen-share-live".into())
                                .flex_none()
                                .child(beat_dot("voice-share-beat", window, cx)),
                        )
                        .child(words(strings.screen_share().your_screen().into()))
                        .child(
                            with_type(div(), TYPE_BADGE)
                                .flex_none()
                                .px(length(COMPONENT_VOICE_PANEL_CHIP_PADDING_INLINE))
                                .rounded_full()
                                .bg(ink.opacity(COMPONENT_VOICE_PANEL_CHIP_OPACITY))
                                .child(quality_label),
                        )
                        .child(icon(
                            IconName::CaretUp,
                            COMPONENT_VOICE_PANEL_CARET_SIZE,
                            ink,
                        ))
                } else if is_starting {
                    pill.child(words(strings.desktop().screen_share_starting().into()))
                } else {
                    pill.child(icon(
                        IconName::MonitorArrowUp,
                        COMPONENT_VOICE_PANEL_PILL_ICON_SIZE,
                        ink,
                    ))
                    .child(words(strings.screen_share().share().into()))
                }
            })
            .when(is_ring_shown, |pill| pill.child(focus_ring(radius, cx)));
        Some(pill.into_any_element())
    }

    /// Under the dock: waiting for the desktop's dialog, a share encoded on the processor, and
    /// the share's problem, each a compact line.
    pub(super) fn render_screen_share_lines(
        voice_entity: &Entity<Voice>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let voice = voice_entity.read(cx);
        let phase = voice.screen_share_phase();
        let problem = voice.screen_share_problem();
        let picker = voice.screen_picker();
        // Linux with the portal: VP8 means VA-API's H.264 was not found (ADR-0054).
        let is_software_encoded = phase == ScreenSharePhase::On
            && picker == ScreenPicker::System
            && voice.screen_share_codec() == VideoCodec::Vp8;
        let strings = strings(cx);
        let tokens = theme(cx);
        let hint_ink = color(tokens.component_voice_panel_hint_text);
        let line = |icon_name: Option<IconName>, text: SharedString| {
            with_type(div(), TYPE_BODY_SM)
                .mt(length(SPACE_2XS))
                .flex()
                .items_center()
                .gap(length(SPACE_2XS))
                .text_color(hint_ink)
                .when_some(icon_name, |line, icon_name| {
                    line.child(icon(
                        icon_name,
                        COMPONENT_VOICE_PANEL_SIGNAL_ICON_SIZE,
                        color(tokens.component_voice_panel_problem_icon),
                    ))
                })
                .child(div().min_w_0().flex_1().child(text))
        };
        let mut lines = Vec::new();
        if phase == ScreenSharePhase::Starting && picker == ScreenPicker::System {
            lines.push(
                line(
                    None,
                    strings.desktop().screen_share_waiting_for_system().into(),
                )
                .debug_selector(|| "voice-screen-share-waiting".into())
                .into_any_element(),
            );
        }
        if is_software_encoded {
            lines.push(
                line(
                    None,
                    strings.desktop().screen_share_software_encoding().into(),
                )
                .debug_selector(|| "voice-screen-share-software-encoding".into())
                .into_any_element(),
            );
        }
        if let Some(problem) = problem {
            let dismiss_voice = voice_entity.downgrade();
            let is_permission = problem == ScreenShareProblem::PermissionDenied;
            lines.push(
                line(
                    Some(IconName::WarningCircle),
                    screen_share_problem_sentence(strings, problem).into(),
                )
                .debug_selector(|| "voice-screen-share-problem".into())
                .when(is_permission && cfg!(target_os = "macos"), |line| {
                    line.flex_wrap().child(
                        Button::new(
                            "voice-screen-share-settings",
                            strings.desktop().open_system_settings(),
                        )
                        .variant(ButtonVariant::Secondary)
                        .on_click(|_, cx| cx.open_url(SCREEN_RECORDING_SETTINGS_URL)),
                    )
                })
                .child(
                    IconButton::close("voice-screen-share-problem-close", strings.common().close())
                        .sizes(
                            COMPONENT_USER_PANEL_BUTTON_SIZE,
                            COMPONENT_VOICE_PANEL_SIGNAL_ICON_SIZE,
                        )
                        .on_click(move |_, cx| {
                            let _ = dismiss_voice.update(cx, Voice::dismiss_screen_share_problem);
                        }),
                )
                .into_any_element(),
            );
        }
        lines
    }

    /// The pill: the picker before sharing, the share's menu while live.
    fn press_share_pill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(voice) = self.voice.clone() else {
            return;
        };
        if voice.read(cx).screen_share_phase() != ScreenSharePhase::On {
            play_interface_sound(InterfaceSound::Press, cx);
            self.press_screen_share(window, cx);
        } else if self.screen_share.options_menu.take().is_some() {
            cx.notify();
        } else {
            self.open_share_menu(SharePage::Main, None, window, cx);
        }
    }

    /// Stops while sharing, else the picker (in-app) or the system's dialog (the call view's
    /// control bar too).
    pub(super) fn press_screen_share(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(voice) = self.voice.clone() else {
            return;
        };
        match voice.read(cx).screen_share_phase() {
            ScreenSharePhase::On => voice.update(cx, Voice::stop_screen_share),
            ScreenSharePhase::Starting => {}
            ScreenSharePhase::Off => self.open_screen_picker(&voice, window, cx),
        }
    }

    /// Opens the in-app picker over the window (macOS, X11, Windows), or starts the share
    /// through the system's dialog (Wayland). Also "switch source" from the share's menu.
    fn open_screen_picker(
        &mut self,
        voice: &Entity<Voice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        voice.update(cx, Voice::start_screen_share);
        if voice.read(cx).screen_sources().is_none() || self.screen_share.picker.is_some() {
            return;
        }
        let strings = strings(cx);
        let shell = cx.entity().downgrade();
        let body = cx.new(|cx| ScreenPickerBody::new(voice.clone(), shell, cx));
        let dialog = cx.new(|cx| {
            ModalDialog::new(
                strings.screen_share().share(),
                strings.common().cancel(),
                window,
                cx,
            )
            .wide()
            .bare()
            .body(body.clone().into())
        });
        body.update(cx, |body, cx| {
            body.dialog = Some(dialog.downgrade());
            window.focus(&body.focus_handle, cx);
        });
        let closed_voice = voice.downgrade();
        let subscription = cx.subscribe(&dialog, move |shell, _, event: &ModalDialogEvent, cx| {
            if *event == ModalDialogEvent::Closed {
                shell.screen_share.picker = None;
                let _ = closed_voice.update(cx, Voice::close_screen_picker);
                cx.notify();
            }
        });
        self.screen_share.picker = Some((dialog, subscription));
        cx.notify();
    }

    /// Opens the share's menu at `page`: over the dock by default, at `place` when given (a
    /// right-click, the picker's chips, a page of the same menu).
    pub(super) fn open_share_menu(
        &mut self,
        page: SharePage,
        place: Option<ShareMenuPlace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(voice) = self.voice.clone() else {
            return;
        };
        let place = if let Some(place) = place {
            place
        } else {
            let Some(dock) = *self.screen_share.row_bounds.read(cx) else {
                return;
            };
            ShareMenuPlace {
                origin: menu_origin_beside(dock, MenuAlignment::Stretch),
                opener: Some(self.screen_share.share_focus.clone()),
                is_from_picker: false,
            }
        };
        voice.update(cx, Voice::refresh_sound_applications);
        let entries = Self::share_menu_entries(page, &voice, &place, cx);
        let label = strings(cx).screen_share().options_menu();
        let is_over_dialogs = place.is_from_picker;
        let menu = cx.new(|cx| {
            let menu = ContextMenu::open(label, entries, place.origin, place.opener, window, cx);
            if is_over_dialogs {
                menu.over_dialogs()
            } else {
                menu
            }
        });
        // A page replacing another closes the one before it: only the open one clears the slot.
        let subscription = cx.subscribe(&menu, |shell, closed, _: &DismissEvent, cx| {
            if shell
                .screen_share
                .options_menu
                .as_ref()
                .is_some_and(|(open, _)| *open == closed)
            {
                shell.screen_share.options_menu = None;
                cx.notify();
            }
        });
        self.screen_share.options_menu = Some((menu, subscription));
        cx.notify();
    }

    /// The rows of a page of the share's menu.
    #[allow(clippy::too_many_lines)] // One menu's entries, in the order they are drawn.
    fn share_menu_entries(
        page: SharePage,
        voice: &Entity<Voice>,
        place: &ShareMenuPlace,
        cx: &mut Context<Self>,
    ) -> Vec<MenuEntry> {
        let strings = strings(cx);
        let shell = cx.entity().downgrade();
        let current_quality = Voice::screen_share_quality(cx);
        let is_sound_on = Voice::is_screen_share_sound_on(cx);
        let (picker, is_on, can_switch_source, applications, chosen, sound) = {
            let voice = voice.read(cx);
            (
                voice.screen_picker(),
                voice.is_sharing_screen(),
                voice.can_switch_screen_source(),
                voice.sound_applications().to_vec(),
                voice
                    .chosen_sound_application()
                    .map(|chosen| chosen.id.clone()),
                voice.shared_sound().clone(),
            )
        };
        let back_to_rows = !place.is_from_picker;
        // A choice goes back to the rows, or closes the picker's menu.
        let after_choice = {
            let shell = shell.clone();
            let place = place.clone();
            move |window: &mut Window, cx: &mut App| {
                if back_to_rows {
                    reopen_share_menu(shell.clone(), SharePage::Main, place.clone())(window, cx);
                }
            }
        };
        let mut entries = Vec::new();
        if page != SharePage::Main && back_to_rows {
            entries.push(MenuEntry::Item(MenuItem::new(
                strings.screen_share().back_to_options(),
                IconName::CaretLeft,
                reopen_share_menu(shell.clone(), SharePage::Main, place.clone()),
            )));
            entries.push(MenuEntry::Separator);
        }
        match page {
            SharePage::Main => {
                if is_on {
                    entries.push(MenuEntry::Header(Arc::new(share_menu_header)));
                }
                entries.push(MenuEntry::Item(
                    MenuItem::new(
                        strings.screen_share().quality_group(),
                        IconName::Gauge,
                        reopen_share_menu(shell.clone(), SharePage::Quality, place.clone()),
                    )
                    .value(
                        strings
                            .screen_share()
                            .quality_value(screen_share_quality_label(current_quality)),
                    ),
                ));
                let is_silent = if is_on {
                    !matches!(sound, SharedSound::FromSource | SharedSound::Application(_))
                } else {
                    !is_sound_on
                };
                entries.push(MenuEntry::Item(
                    MenuItem::new(
                        strings.screen_share().shared_sound_row(),
                        if is_silent {
                            IconName::SpeakerSlash
                        } else {
                            IconName::SpeakerHigh
                        },
                        reopen_share_menu(shell.clone(), SharePage::Sound, place.clone()),
                    )
                    .value(sound_value(strings, is_on, &sound, is_sound_on)),
                ));
                if let Some(tip) = sound_tip(strings, is_on, &sound) {
                    entries.push(MenuEntry::Note {
                        text: tip.into(),
                        is_warning: false,
                    });
                }
                if is_on && can_switch_source {
                    let switch_shell = shell.clone();
                    let switch_voice = voice.clone();
                    entries.push(MenuEntry::Item(MenuItem::new(
                        strings.desktop().screen_share_switch_source(),
                        IconName::MonitorArrowUp,
                        move |window, cx| {
                            let _ = switch_shell.update(cx, |shell, cx| {
                                shell.open_screen_picker(&switch_voice, window, cx);
                            });
                        },
                    )));
                }
                if is_on {
                    let stop_voice = voice.downgrade();
                    entries.push(MenuEntry::Item(
                        MenuItem::new(
                            strings.screen_share().stop(),
                            IconName::Square,
                            move |_, cx| {
                                let _ = stop_voice.update(cx, Voice::stop_screen_share);
                            },
                        )
                        .stop_pill(),
                    ));
                }
            }
            SharePage::Quality => {
                let hints = strings.screen_share().quality_hints();
                for quality in SCREEN_SHARE_QUALITIES {
                    let quality_voice = voice.downgrade();
                    let after_choice = after_choice.clone();
                    entries.push(MenuEntry::Item(
                        MenuItem::new(
                            screen_share_quality_label(quality),
                            IconName::Check,
                            move |window, cx| {
                                let _ = quality_voice.update(cx, |voice, cx| {
                                    voice.set_screen_share_quality(quality, cx);
                                });
                                after_choice(window, cx);
                            },
                        )
                        .description(match quality {
                            mellow_media::ScreenShareQuality::Standard => hints.key_720p(),
                            mellow_media::ScreenShareQuality::High => hints.key_1080p(),
                            mellow_media::ScreenShareQuality::Highest => hints.key_1440p(),
                        })
                        .checked(Some(quality == current_quality)),
                    ));
                }
            }
            SharePage::Sound => {
                let sound_voice = voice.downgrade();
                let sound_after_choice = after_choice.clone();
                let mut sound_item = MenuItem::new(
                    strings.desktop().screen_share_sound(),
                    IconName::SpeakerHigh,
                    move |window, cx| {
                        let _ = sound_voice.update(cx, |voice, cx| {
                            voice.set_screen_share_sound_on(!is_sound_on, cx);
                        });
                        sound_after_choice(window, cx);
                    },
                )
                .checked(Some(is_sound_on));
                if is_on {
                    sound_item =
                        sound_item.description(strings.desktop().screen_share_sound_next_share());
                }
                entries.push(MenuEntry::Item(sound_item));
                if picker == ScreenPicker::System && is_sound_on {
                    for application in applications {
                        let application_voice = voice.downgrade();
                        let after_choice = after_choice.clone();
                        let is_chosen = chosen.as_deref() == Some(application.id.as_str());
                        let label = strings.desktop().screen_share_sound_of(&application.name);
                        entries.push(MenuEntry::Item(
                            MenuItem::new(label, IconName::MusicNotes, move |window, cx| {
                                let choice = (!is_chosen).then(|| application.clone());
                                let _ = application_voice.update(cx, |voice, cx| {
                                    voice.choose_sound_application(choice, cx);
                                });
                                after_choice(window, cx);
                            })
                            .description(strings.desktop().screen_share_sound_of_hint())
                            .checked(Some(is_chosen)),
                        ));
                    }
                }
                entries.push(MenuEntry::Separator);
                let help_shell = shell.clone();
                entries.push(MenuEntry::Item(MenuItem::new(
                    strings.desktop().screen_sound_help_open(),
                    IconName::Lightbulb,
                    move |window, cx| {
                        let _ = help_shell.update(cx, |shell, cx| {
                            shell.open_screen_sound_help(window, cx);
                        });
                    },
                )));
            }
        }
        entries
    }

    /// The camera's choice: a right-click, Shift+F10 or the Menu key on the camera key. Over the
    /// dock, like the share's menu; the choice applies live.
    pub(super) fn open_camera_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(voice) = self.voice.clone() else {
            return false;
        };
        let Some(dock) = *self.screen_share.row_bounds.read(cx) else {
            return false;
        };
        let origin = menu_origin_beside(dock, MenuAlignment::Stretch);
        voice.update(cx, Voice::refresh_cameras);
        let strings = strings(cx);
        let chosen = crate::voice::current_settings(cx).camera_device_id;
        let cameras: Vec<(String, String)> = voice
            .read(cx)
            .listed_cameras()
            .unwrap_or_default()
            .iter()
            .filter(|camera| !camera.is_unnamed())
            .map(|camera| (camera.id.clone(), camera.name.clone()))
            .collect();
        let is_default = chosen
            .as_ref()
            .is_none_or(|chosen| !cameras.iter().any(|(id, _)| id == chosen));
        let choose = |device_id: Option<String>| {
            move |_: &mut Window, cx: &mut App| {
                let device_id = device_id.clone();
                change_voice_settings(cx, move |settings| settings.camera_device_id = device_id);
            }
        };
        let mut entries = vec![MenuEntry::Item(
            MenuItem::new(
                strings.camera().default_camera(),
                IconName::Check,
                choose(None),
            )
            .checked(Some(is_default)),
        )];
        entries.extend(cameras.into_iter().map(|(id, name)| {
            let is_chosen = chosen.as_deref() == Some(id.as_str());
            MenuEntry::Item(
                MenuItem::new(name, IconName::Check, choose(Some(id))).checked(Some(is_chosen)),
            )
        }));
        let opener = window.focused(cx);
        let label = strings.camera().options_menu();
        let menu = cx.new(|cx| ContextMenu::open(label, entries, origin, opener, window, cx));
        let subscription = cx.subscribe(&menu, |shell, closed, _: &DismissEvent, cx| {
            if shell
                .screen_share
                .camera_menu
                .as_ref()
                .is_some_and(|(open, _)| *open == closed)
            {
                shell.screen_share.camera_menu = None;
                cx.notify();
            }
        });
        self.screen_share.camera_menu = Some((menu, subscription));
        cx.notify();
        true
    }

    fn open_screen_sound_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(voice) = self.voice.as_ref() else {
            return;
        };
        let picker = voice.read(cx).screen_picker();
        let strings = strings(cx);
        window.focus(&self.screen_share.share_focus, cx);
        let body = cx.new(|_| ScreenSoundHelp { picker });
        let dialog = cx.new(|cx| {
            ModalDialog::new(
                strings.desktop().screen_sound_help_title(),
                strings.screen_share().sound_help().close(),
                window,
                cx,
            )
            .body(body.into())
        });
        let subscription = cx.subscribe(&dialog, |shell, _, event: &ModalDialogEvent, cx| {
            if *event == ModalDialogEvent::Closed {
                shell.screen_share.sound_help = None;
                cx.notify();
            }
        });
        self.screen_share.sound_help = Some((dialog, subscription));
        cx.notify();
    }

    /// The share's menus and dialogs, while the call lasts.
    pub(super) fn render_screen_share_overlays(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let is_in_call = self
            .voice
            .as_ref()
            .is_some_and(|voice| voice.read(cx).channel_id().is_some());
        let is_picker_wanted = self
            .voice
            .as_ref()
            .is_some_and(|voice| voice.read(cx).screen_sources().is_some());
        if !is_in_call && self.screen_share.is_open() {
            cx.defer_in(window, |shell, _, cx| {
                shell.screen_share.options_menu = None;
                shell.screen_share.camera_menu = None;
                shell.screen_share.picker = None;
                shell.screen_share.sound_help = None;
                cx.notify();
            });
            return Vec::new();
        }
        // The share started, or the call ended: the picker goes, focus back on the dock.
        if !is_picker_wanted && let Some((dialog, _)) = self.screen_share.picker.as_ref() {
            let dialog = dialog.clone();
            cx.defer_in(window, move |_, window, cx| {
                dialog.update(cx, |dialog, cx| dialog.request_close(window, cx));
            });
        }
        let mut overlays: Vec<AnyElement> = self
            .screen_share
            .options_menu
            .iter()
            .chain(self.screen_share.camera_menu.iter())
            .map(|(menu, _)| menu.clone().into_any_element())
            .collect();
        overlays.extend(
            self.screen_share
                .picker
                .iter()
                .chain(self.screen_share.sound_help.iter())
                .map(|(dialog, _)| dialog.clone().into_any_element()),
        );
        overlays
    }
}

/// The in-app picker, inside a bare dialog it fills (owner's mockup, 2026-12-08). Follows the
/// voice's list; one Tab stop for the sources, whose arrows move the choice and Enter shares it.
pub(super) struct ScreenPickerBody {
    voice: Entity<Voice>,
    shell: WeakEntity<DuskShell>,
    dialog: Option<WeakEntity<ModalDialog>>,
    focus_handle: FocusHandle,
    /// The open tab: screens or windows.
    kind: ScreenSourceKind,
    /// The source one click chose; the first of the tab until then.
    chosen_id: Option<String>,
    _observation: Subscription,
}

/// A source as the picker lists it, with its name.
struct PickerSource {
    card: ScreenSourceCard,
    name: String,
}

impl ScreenPickerBody {
    fn new(voice: Entity<Voice>, shell: WeakEntity<DuskShell>, cx: &mut Context<Self>) -> Self {
        let observation = cx.observe(&voice, |_, _, cx| cx.notify());
        Self {
            voice,
            shell,
            dialog: None,
            focus_handle: cx.focus_handle().tab_stop(true),
            kind: ScreenSourceKind::Display,
            chosen_id: None,
            _observation: observation,
        }
    }

    /// The listed sources, named, in the list's order.
    fn sources(&self, cx: &App) -> Option<Vec<PickerSource>> {
        let strings = strings(cx);
        let Some(ScreenSourceListing::Listed(cards)) = self.voice.read(cx).screen_sources() else {
            return None;
        };
        let mut display_number = 0;
        Some(
            cards
                .iter()
                .map(|card| {
                    if card.kind == ScreenSourceKind::Display {
                        display_number += 1;
                    }
                    PickerSource {
                        name: card_name(strings, card, display_number),
                        card: card.clone(),
                    }
                })
                .collect(),
        )
    }

    fn columns(kind: ScreenSourceKind) -> usize {
        let columns = match kind {
            ScreenSourceKind::Display => COMPONENT_SCREEN_PICKER_SCREEN_COLUMNS,
            ScreenSourceKind::Window => COMPONENT_SCREEN_PICKER_WINDOW_COLUMNS,
        };
        // Column counts are small whole numbers in the tokens.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let columns = columns as usize;
        columns.max(1)
    }

    /// The chosen source among `shown`: the one clicked, else the first.
    fn chosen_index(&self, shown: &[&PickerSource]) -> Option<usize> {
        self.chosen_id
            .as_ref()
            .and_then(|chosen| shown.iter().position(|source| source.card.id == *chosen))
            .or_else(|| (!shown.is_empty()).then_some(0))
    }

    fn share(&self, source_id: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog.as_ref().and_then(WeakEntity::upgrade) {
            dialog.update(cx, |dialog, cx| dialog.request_close(window, cx));
        }
        self.voice
            .update(cx, |voice, cx| voice.share_screen_source(source_id, cx));
    }

    fn choose_tab(&mut self, kind: ScreenSourceKind, cx: &mut Context<Self>) {
        if self.kind != kind {
            play_interface_sound(InterfaceSound::Navigate, cx);
            self.kind = kind;
            self.chosen_id = None;
            cx.notify();
        }
    }

    /// Arrows move the choice through the sheet's rows; Enter shares it.
    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let Some(sources) = self.sources(cx) else {
            return;
        };
        let shown: Vec<&PickerSource> = sources
            .iter()
            .filter(|source| source.card.kind == self.kind)
            .collect();
        let Some(current) = self.chosen_index(&shown) else {
            return;
        };
        let columns = Self::columns(self.kind);
        let next = match event.keystroke.key.as_str() {
            "left" => current.checked_sub(1),
            "right" => Some(current + 1),
            "up" => current.checked_sub(columns),
            "down" => Some(current + columns),
            "enter" => {
                cx.stop_propagation();
                self.share(shown[current].card.id.clone(), window, cx);
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        if let Some(next) = next.filter(|next| *next < shown.len()) {
            self.chosen_id = Some(shown[next].card.id.clone());
            cx.notify();
        }
    }

    /// A source on the sheet: its picture and its name (wrapped, never cut). Hover lifts it, one
    /// click chooses it (apricot ring and check), a double click shares it.
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_source(
        source: &PickerSource,
        is_chosen: bool,
        is_ring_shown: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let card = &source.card;
        let id = ElementId::from(SharedString::from(format!("screen-source-{}", card.id)));
        let hover = remembered_hover(&id, window, cx);
        let is_hovered = *hover.read(cx);
        let lift = spring(
            child_id(&id, "lift"),
            if is_hovered {
                COMPONENT_SCREEN_PICKER_SOURCE_LIFT
            } else {
                0.0
            },
            Spring::new(animation_duration(
                COMPONENT_ICON_BUTTON_ICON_SPRING_RESPONSE,
                cx,
            ))
            .with_damping(COMPONENT_ICON_BUTTON_ICON_SPRING_DAMPING),
            window,
            cx,
        );
        let application = card.application_name.clone().filter(|application| {
            card.kind == ScreenSourceKind::Window && *application != source.name
        });
        let placeholder_icon = match card.kind {
            ScreenSourceKind::Display => IconName::MonitorArrowUp,
            ScreenSourceKind::Window => IconName::SquaresFour,
        };
        let source_id = card.id.clone();
        let label = strings(cx)
            .desktop()
            .screen_picker_share_source(&source.name);
        let rem_size = window.rem_size();
        let check_offset =
            COMPONENT_SCREEN_PICKER_SOURCE_PADDING + COMPONENT_SCREEN_PICKER_CHECK_INSET;
        div()
            .id(id)
            .debug_selector({
                let source_id = card.id.clone();
                move || format!("screen-source-{source_id}")
            })
            .role(Role::RadioButton)
            .aria_label(label)
            .aria_toggled(if is_chosen {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            })
            .relative()
            .top(length(-lift))
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(length(COMPONENT_SCREEN_PICKER_SOURCE_GAP))
            .p(length(COMPONENT_SCREEN_PICKER_SOURCE_PADDING))
            .rounded(length(COMPONENT_SCREEN_PICKER_SOURCE_RADIUS))
            // The ring is the border, so choosing does not move anything.
            .border(length(COMPONENT_SCREEN_PICKER_SOURCE_RING_WIDTH))
            .border_color(if is_chosen {
                color(tokens.component_screen_picker_source_ring)
            } else {
                gpui::transparent_black()
            })
            .map(|source| {
                if is_chosen {
                    source.bg(color(
                        tokens.component_screen_picker_source_background_selected,
                    ))
                } else if is_hovered {
                    source.bg(color(tokens.component_screen_picker_card_background_hover))
                } else {
                    source
                }
            })
            .cursor_pointer()
            .on_hover(move |is_hovered, _, cx| {
                hover.update(cx, |remembered, cx| {
                    *remembered = *is_hovered;
                    cx.notify();
                });
            })
            .on_click(cx.listener(move |body, event: &ClickEvent, window, cx| {
                window.focus(&body.focus_handle, cx);
                if event.click_count() >= 2 {
                    body.share(source_id.clone(), window, cx);
                } else {
                    play_interface_sound(InterfaceSound::Press, cx);
                    body.chosen_id = Some(source_id.clone());
                    cx.notify();
                }
            }))
            .child(
                div()
                    .w_full()
                    .aspect_ratio(COMPONENT_SCREEN_PICKER_THUMBNAIL_ASPECT_RATIO)
                    .overflow_hidden()
                    .rounded(length(COMPONENT_SCREEN_PICKER_THUMBNAIL_RADIUS))
                    .bg(color(tokens.component_screen_picker_thumbnail_background))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|frame| match card.thumbnail.as_ref() {
                        Some(picture) => frame.child(
                            video_view(picture, VideoFit::Contain)
                                .rounded(length(COMPONENT_SCREEN_PICKER_THUMBNAIL_RADIUS)),
                        ),
                        None => frame.child(icon(
                            placeholder_icon,
                            COMPONENT_SCREEN_PICKER_THUMBNAIL_ICON_SIZE,
                            color(tokens.component_screen_picker_thumbnail_icon),
                        )),
                    }),
            )
            .child(
                with_type(div(), TYPE_BUTTON)
                    .px(length(SPACE_3XS))
                    .text_color(color(tokens.component_screen_picker_card_text))
                    .child(source.name.clone()),
            )
            .children(application.map(|application| {
                with_type(div(), TYPE_BODY_SM)
                    .px(length(SPACE_3XS))
                    .text_color(color(tokens.component_screen_picker_card_hint_text))
                    .child(application)
            }))
            .when(is_chosen, |source| {
                let mut shadows = lip_shadow(
                    color(tokens.component_screen_picker_check_lip),
                    COMPONENT_SCREEN_PICKER_CHECK_LIP_HEIGHT,
                    rem_size,
                );
                shadows.push(BoxShadow {
                    color: color(tokens.component_screen_picker_sheet_background),
                    offset: point(px(0.0), px(0.0)),
                    blur_radius: px(0.0),
                    spread_radius: length(COMPONENT_SCREEN_PICKER_SOURCE_RING_WIDTH)
                        .to_pixels(rem_size),
                    inset: false,
                });
                source.child(
                    div()
                        .absolute()
                        .top(length(check_offset))
                        .right(length(check_offset))
                        .size(length(COMPONENT_SCREEN_PICKER_CHECK_SIZE))
                        .rounded_full()
                        .bg(color(tokens.component_screen_picker_check_background))
                        .shadow(shadows)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(
                            IconName::Check,
                            COMPONENT_SCREEN_PICKER_CHECK_ICON_SIZE,
                            color(tokens.component_screen_picker_check_icon),
                        )),
                )
            })
            .when(is_chosen && is_ring_shown, |source| {
                source.child(inset_focus_ring(COMPONENT_SCREEN_PICKER_SOURCE_RADIUS, cx))
            })
            .into_any_element()
    }

    /// The tabs: screens and windows with their counts, over a dotted track whose apricot bar
    /// springs under the open one.
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_tabs(
        &self,
        counts: [(ScreenSourceKind, &'static str, usize); 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let open_index = counts
            .iter()
            .position(|(kind, _, _)| *kind == self.kind)
            .unwrap_or_default();
        let mut tabs = Vec::new();
        for (index, (kind, title, count)) in counts.into_iter().enumerate() {
            let is_open = kind == self.kind;
            let id = ElementId::named_usize("screen-picker-tab", index);
            let focus = remembered_focus_handle(&id, window, cx);
            let is_ring_shown = is_focus_visible(&focus, window);
            let (text, count_fill, count_text) = if is_open {
                (
                    tokens.component_screen_picker_tab_text_selected,
                    tokens.component_screen_picker_count_background_selected,
                    tokens.component_screen_picker_count_text_selected,
                )
            } else {
                (
                    tokens.component_screen_picker_tab_text,
                    tokens.component_screen_picker_count_background,
                    tokens.component_screen_picker_count_text,
                )
            };
            tabs.push(
                with_type(div(), TYPE_BUTTON)
                    .id(id)
                    .role(Role::Tab)
                    .aria_label(format!("{title} ({count})"))
                    .aria_selected(is_open)
                    .track_focus(&focus)
                    .relative()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(length(COMPONENT_SCREEN_PICKER_TAB_GAP))
                    .h(length(COMPONENT_SCREEN_PICKER_TAB_HEIGHT))
                    .text_color(color(text))
                    .cursor_pointer()
                    .on_click(cx.listener(move |body, _: &ClickEvent, _, cx| {
                        body.choose_tab(kind, cx);
                    }))
                    .child(title)
                    .child(
                        with_type(div(), TYPE_BADGE)
                            .flex()
                            .items_center()
                            .justify_center()
                            .min_w(length(COMPONENT_SCREEN_PICKER_COUNT_HEIGHT))
                            .h(length(COMPONENT_SCREEN_PICKER_COUNT_HEIGHT))
                            .px(length(COMPONENT_SCREEN_PICKER_COUNT_PADDING_INLINE))
                            .rounded_full()
                            .bg(color(count_fill))
                            .text_color(color(count_text))
                            .child(count.to_string()),
                    )
                    .when(is_ring_shown, |tab| {
                        tab.child(focus_ring(COMPONENT_SCREEN_PICKER_TAB_HEIGHT / 2.0, cx))
                    }),
            );
        }
        // The bar's start, as a share of the track: half of it per tab.
        #[allow(clippy::cast_precision_loss)] // Two tabs.
        let target = open_index as f32 / 2.0;
        let bar_start = spring(
            ElementId::from("screen-picker-bar"),
            target,
            Spring::new(animation_duration(
                COMPONENT_ICON_BUTTON_ICON_SPRING_RESPONSE,
                cx,
            ))
            .with_damping(COMPONENT_ICON_BUTTON_ICON_SPRING_DAMPING),
            window,
            cx,
        );
        let bar = color(tokens.component_screen_picker_bar);
        let knob_outer =
            COMPONENT_SCREEN_PICKER_KNOB_SIZE + 2.0 * COMPONENT_SCREEN_PICKER_KNOB_RING_WIDTH;
        let knob = div()
            .absolute()
            .left(relative(0.5))
            .ml(length(-knob_outer / 2.0))
            .top(length(
                (COMPONENT_SCREEN_PICKER_BAR_HEIGHT - knob_outer) / 2.0,
            ))
            .size(length(knob_outer))
            .rounded_full()
            .border(length(COMPONENT_SCREEN_PICKER_KNOB_RING_WIDTH))
            .border_color(color(tokens.component_screen_picker_knob_ring))
            .bg(bar);
        let track = div()
            .relative()
            .mx(length(COMPONENT_SCREEN_PICKER_TRACK_INSET))
            .h(length(COMPONENT_SCREEN_PICKER_TRACK_HEIGHT))
            .child(dotted_track(cx))
            .child(
                div()
                    .absolute()
                    .top(length(
                        (COMPONENT_SCREEN_PICKER_TRACK_HEIGHT - COMPONENT_SCREEN_PICKER_BAR_HEIGHT)
                            / 2.0,
                    ))
                    .left(relative(bar_start))
                    .w(relative(0.5))
                    .h(length(COMPONENT_SCREEN_PICKER_BAR_HEIGHT))
                    .rounded_full()
                    .bg(bar)
                    .child(knob),
            );
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("screen-picker-tabs")
                    .role(Role::TabList)
                    .flex()
                    .children(tabs),
            )
            .child(track)
            .into_any_element()
    }

    /// A chip at the foot: the quality or the sound, opening its choices over the dialog.
    #[allow(clippy::too_many_arguments)] // A chip's words and look, from the picker's render.
    fn render_chip(
        &self,
        id: &'static str,
        lead: IconName,
        is_lead_on: bool,
        text: SharedString,
        page: SharePage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let id = ElementId::from(id);
        let focus = remembered_focus_handle(&id, window, cx);
        let hover = remembered_hover(&id, window, cx);
        let bounds = remembered_bounds(&id, window, cx);
        let is_hovered = *hover.read(cx);
        let is_ring_shown = is_focus_visible(&focus, window);
        let radius = COMPONENT_SCREEN_PICKER_CHIP_HEIGHT / 2.0;
        let shell = self.shell.clone();
        let chip_focus = focus.clone();
        let chip_bounds = bounds.clone();
        with_type(div(), TYPE_BUTTON)
            .id(id)
            .role(Role::Button)
            .aria_label(text.clone())
            .track_focus(&focus)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(length(COMPONENT_SCREEN_PICKER_CHIP_GAP))
            .min_h(length(COMPONENT_SCREEN_PICKER_CHIP_HEIGHT))
            .pl(length(COMPONENT_SCREEN_PICKER_CHIP_PADDING_START))
            .pr(length(COMPONENT_SCREEN_PICKER_CHIP_PADDING_END))
            .rounded(length(radius))
            .bg(color(if is_hovered {
                tokens.component_screen_picker_chip_background_hover
            } else {
                tokens.component_screen_picker_chip_background
            }))
            .shadow(lip_shadow(
                color(tokens.component_screen_picker_chip_lip),
                COMPONENT_CHAT_HEADER_ROUND_LIP_HEIGHT,
                window.rem_size(),
            ))
            .text_color(color(tokens.component_screen_picker_chip_text))
            .cursor_pointer()
            .on_hover(move |is_hovered, _, cx| {
                hover.update(cx, |remembered, cx| {
                    *remembered = *is_hovered;
                    cx.notify();
                });
            })
            .on_click(move |_, window, cx| {
                play_interface_sound(InterfaceSound::Press, cx);
                let Some(drawn) = *chip_bounds.read(cx) else {
                    return;
                };
                let place = ShareMenuPlace {
                    origin: menu_origin_beside(drawn, MenuAlignment::Start),
                    opener: Some(chip_focus.clone()),
                    is_from_picker: true,
                };
                let _ = shell.update(cx, |shell, cx| {
                    shell.open_share_menu(page, Some(place), window, cx);
                });
            })
            .child(icon(
                lead,
                COMPONENT_SCREEN_PICKER_CHIP_ICON_SIZE,
                color(if is_lead_on {
                    tokens.component_screen_picker_chip_icon_on
                } else {
                    tokens.component_screen_picker_chip_icon
                }),
            ))
            .child(div().min_w_0().child(text))
            .child(icon(
                IconName::CaretDown,
                COMPONENT_VOICE_PANEL_CARET_SIZE,
                color(tokens.component_screen_picker_chip_icon),
            ))
            .child(bounds_recorder(bounds))
            .when(is_ring_shown, |chip| chip.child(focus_ring(radius, cx)))
            .into_any_element()
    }
}

/// The tabs' dotted track (`.track::before`): small dots across its middle.
fn dotted_track(cx: &App) -> impl IntoElement {
    let dot = color(theme(cx).component_screen_picker_track_dot);
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let middle = bounds.origin.y + bounds.size.height / 2.0;
            // In token pixels, scaled to the window's text size where painted.
            let scale = token_pixel_scale(window);
            let width = f32::from(bounds.size.width) / scale;
            let diameter = COMPONENT_SCREEN_PICKER_TRACK_DOT_SIZE * scale;
            let mut x = COMPONENT_SCREEN_PICKER_TRACK_DOT_SPACING / 2.0;
            while x < width {
                let origin = point(
                    bounds.origin.x + px(x * scale - diameter / 2.0),
                    middle - px(diameter / 2.0),
                );
                window.paint_quad(
                    fill(Bounds::new(origin, size(px(diameter), px(diameter))), dot)
                        .corner_radii(px(diameter / 2.0)),
                );
                x += COMPONENT_SCREEN_PICKER_TRACK_DOT_SPACING;
            }
        },
    )
    .absolute()
    .inset_0()
}

impl ScreenPickerBody {
    /// The sheet of sources under its tabs, or why there is none.
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_sources(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, Option<(String, String)>) {
        let strings = strings(cx);
        let tokens = theme(cx);
        let sentence = |text: &'static str| {
            with_type(div(), TYPE_BODY)
                .text_color(color(tokens.component_screen_picker_card_hint_text))
                .child(text)
                .into_any_element()
        };
        let listing = self.voice.read(cx).screen_sources().cloned();
        if let Some(ScreenSourceListing::Failed(problem)) = listing {
            let failed = div()
                .flex()
                .flex_col()
                .items_start()
                .gap(length(SPACE_XS))
                .child(sentence(screen_share_problem_sentence(strings, problem)))
                .when(
                    problem == ScreenShareProblem::PermissionDenied && cfg!(target_os = "macos"),
                    |content| {
                        content.child(
                            Button::new(
                                "screen-picker-settings",
                                strings.desktop().open_system_settings(),
                            )
                            .variant(ButtonVariant::Secondary)
                            .on_click(|_, cx| cx.open_url(SCREEN_RECORDING_SETTINGS_URL)),
                        )
                    },
                )
                .into_any_element();
            return (failed, None);
        }
        let Some(sources) = self.sources(cx) else {
            return (sentence(strings.desktop().screen_picker_loading()), None);
        };
        if sources.is_empty() {
            return (sentence(strings.desktop().screen_picker_empty()), None);
        }
        let count_of = |kind| {
            sources
                .iter()
                .filter(|source| source.card.kind == kind)
                .count()
        };
        // At first, the tab with something in it.
        if self.chosen_id.is_none() && count_of(self.kind) == 0 {
            self.kind = match self.kind {
                ScreenSourceKind::Display => ScreenSourceKind::Window,
                ScreenSourceKind::Window => ScreenSourceKind::Display,
            };
        }
        let counts = [
            (
                ScreenSourceKind::Display,
                strings.desktop().screen_picker_screens(),
                count_of(ScreenSourceKind::Display),
            ),
            (
                ScreenSourceKind::Window,
                strings.desktop().screen_picker_windows(),
                count_of(ScreenSourceKind::Window),
            ),
        ];
        let tabs = self.render_tabs(counts, window, cx);
        let shown: Vec<&PickerSource> = sources
            .iter()
            .filter(|source| source.card.kind == self.kind)
            .collect();
        let chosen_index = self.chosen_index(&shown);
        let chosen =
            chosen_index.map(|index| (shown[index].card.id.clone(), shown[index].name.clone()));
        let is_ring_shown = is_focus_visible(&self.focus_handle, window);
        let columns = Self::columns(self.kind);
        let mut rows = Vec::new();
        for (row_index, row) in shown.chunks(columns).enumerate() {
            let mut cells: Vec<AnyElement> = Vec::new();
            for (column, source) in row.iter().enumerate() {
                let index = row_index * columns + column;
                cells.push(Self::render_source(
                    source,
                    Some(index) == chosen_index,
                    is_ring_shown,
                    window,
                    cx,
                ));
            }
            // A short last row keeps the columns' width.
            cells.extend((row.len()..columns).map(|_| div().flex_1().min_w_0().into_any_element()));
            rows.push(
                div()
                    .flex()
                    .items_start()
                    .gap(length(COMPONENT_SCREEN_PICKER_GAP))
                    .children(cells),
            );
        }
        let sheet = div()
            .id("screen-picker-sources")
            .role(Role::RadioGroup)
            .aria_label(match self.kind {
                ScreenSourceKind::Display => strings.desktop().screen_picker_screens(),
                ScreenSourceKind::Window => strings.desktop().screen_picker_windows(),
            })
            .mt(length(COMPONENT_SCREEN_PICKER_SHEET_GAP))
            .max_h(length(COMPONENT_SCREEN_PICKER_LIST_MAX_HEIGHT))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(length(COMPONENT_SCREEN_PICKER_GAP))
            .p(length(COMPONENT_SCREEN_PICKER_SHEET_PADDING))
            .rounded(length(COMPONENT_SCREEN_PICKER_SHEET_RADIUS))
            .bg(color(tokens.component_screen_picker_sheet_background))
            .when(shown.is_empty(), |sheet| {
                sheet.child(sentence(strings.desktop().screen_picker_empty()))
            })
            .children(rows);
        (
            div()
                .flex()
                .flex_col()
                .child(tabs)
                .child(sheet)
                .into_any_element(),
            chosen,
        )
    }
}

impl Render for ScreenPickerBody {
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let strings = strings(cx);
        let tokens = theme(cx);
        let dialog = self.dialog.clone();
        let corners = pebble_corners(COMPONENT_SCREEN_PICKER_HEAD_ICON_SIZE);
        let head = div()
            .flex()
            .items_center()
            .gap(length(COMPONENT_SCREEN_PICKER_HEAD_GAP))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(length(COMPONENT_SCREEN_PICKER_HEAD_ICON_SIZE))
                    .rounded_tl(length(corners.top_left))
                    .rounded_tr(length(corners.top_right))
                    .rounded_br(length(corners.bottom_right))
                    .rounded_bl(length(corners.bottom_left))
                    .bg(color(tokens.component_screen_picker_head_icon_background))
                    .child(icon(
                        IconName::MonitorArrowUp,
                        COMPONENT_SCREEN_PICKER_HEAD_ICON_GLYPH_SIZE,
                        color(tokens.component_screen_picker_head_icon),
                    )),
            )
            .child(
                with_type(div(), TYPE_HEADING_LG)
                    .flex_1()
                    .min_w_0()
                    .text_color(color(tokens.component_dialog_title_text))
                    .child(strings.screen_share().share()),
            )
            .child(
                IconButton::close("screen-picker-close", strings.common().close()).on_click(
                    move |window, cx| {
                        if let Some(dialog) = dialog.as_ref().and_then(WeakEntity::upgrade) {
                            dialog.update(cx, |dialog, cx| dialog.request_close(window, cx));
                        }
                    },
                ),
            );
        let (sources, chosen) = self.render_sources(window, cx);

        let quality_label = screen_share_quality_label(Voice::screen_share_quality(cx));
        let is_sound_on = Voice::is_screen_share_sound_on(cx);
        let quality_chip = self.render_chip(
            "screen-picker-quality",
            IconName::Gauge,
            false,
            strings.screen_share().quality_value(quality_label).into(),
            SharePage::Quality,
            window,
            cx,
        );
        let sound_chip = self.render_chip(
            "screen-picker-sound",
            if is_sound_on {
                IconName::SpeakerHigh
            } else {
                IconName::SpeakerSlash
            },
            is_sound_on,
            if is_sound_on {
                strings.desktop().screen_picker_with_sound_chip()
            } else {
                strings.desktop().screen_picker_without_sound_chip()
            }
            .into(),
            SharePage::Sound,
            window,
            cx,
        );
        let body = cx.entity().downgrade();
        let foot = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(length(COMPONENT_SCREEN_PICKER_FOOT_GAP))
            .child(quality_chip)
            .child(sound_chip)
            .child(div().flex_1())
            .children(chosen.map(|(source_id, name)| {
                Button::new(
                    "screen-picker-share",
                    strings.desktop().screen_picker_share_source(&name),
                )
                .variant(ButtonVariant::Primary)
                .leading_icon(
                    IconName::MonitorArrowUp,
                    COMPONENT_SCREEN_PICKER_CHIP_ICON_SIZE,
                )
                .debug_selector("screen-picker-share")
                .on_click(move |window, cx| {
                    let source_id = source_id.clone();
                    let _ = body.update(cx, |body, cx| body.share(source_id, window, cx));
                })
            }));

        div()
            .debug_selector(|| "screen-picker".into())
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .flex()
            .flex_col()
            .gap(length(COMPONENT_SCREEN_PICKER_SHEET_GAP))
            .child(head)
            .child(sources)
            .child(foot)
    }
}

/// The share's sound, in a few sentences adapted to this system (the web's dialog explains
/// `pactl` commands a browser needs; the desktop captures the sound itself).
struct ScreenSoundHelp {
    picker: ScreenPicker,
}

impl Render for ScreenSoundHelp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let strings = strings(cx);
        let desktop = strings.desktop();
        let tokens = theme(cx);
        let sentences = [
            Some(desktop.screen_sound_help_screen()),
            Some(desktop.screen_sound_help_window()),
            (self.picker == ScreenPicker::System).then(|| desktop.screen_sound_help_wayland()),
            cfg!(target_os = "macos").then(|| desktop.screen_sound_help_macos()),
            Some(desktop.screen_sound_help_off()),
        ];
        div()
            .debug_selector(|| "screen-sound-help".into())
            .flex()
            .flex_col()
            .gap(length(SPACE_XS))
            .children(sentences.into_iter().flatten().map(|sentence| {
                with_type(div(), TYPE_BODY)
                    .text_color(color(tokens.component_dialog_body_text))
                    .child(sentence)
            }))
    }
}

#[cfg(test)]
#[path = "screen_share_host_tests.rs"]
mod tests;
