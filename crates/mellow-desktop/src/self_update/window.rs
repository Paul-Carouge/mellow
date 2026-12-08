//! The "update ready" window (ADR-0057; owner's mockup, 2026-12-08): Melli in an apricot glow,
//! the versions, the signed release notes, Update and restart, Later, and the quit hint; during a
//! call the update waits, and while it installs the window says so until the app restarts. It
//! opens by itself once per version and process, over the main window only (the shell draws it),
//! and the user card's update button opens it again. Tab stays inside, Esc and the scrim close
//! it except while installing, and focus goes back where it came from.

use gpui::{
    Animation, AnimationExt as _, App, AppContext as _, BoxShadow, Context, ElementId, Entity,
    FocusHandle, Global, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, anchored, deferred, div, point, prelude::FluentBuilder as _, px,
    relative,
};
use mellow_client_core::interface_sounds::InterfaceSound;
use semver::Version;

use super::release_notes::ReleaseNotes;
use super::{SelfUpdate, UpdateStatus, is_in_call, self_update};
use crate::components::{
    Button, ButtonSize, ButtonVariant, FocusNextControl, FocusPreviousControl, IconButton,
    LOOPING_ANIMATION_FRAMES_PER_SECOND, Melli, MelliState, easing, focus_next_inside,
    focus_previous_inside, icon, shadow, with_type,
};
use crate::i18n::strings;
use crate::interface_sounds::play_interface_sound;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_CONTEXT_MENU_BORDER_WIDTH, COMPONENT_DIALOG_ENTER_DURATION, COMPONENT_DIALOG_MARGIN,
    COMPONENT_UPDATE_WINDOW_ACTIONS_GAP, COMPONENT_UPDATE_WINDOW_ACTIONS_TOP,
    COMPONENT_UPDATE_WINDOW_BUTTON_ICON_SIZE, COMPONENT_UPDATE_WINDOW_CHIP_ICON_SIZE,
    COMPONENT_UPDATE_WINDOW_CHIP_SIZE, COMPONENT_UPDATE_WINDOW_GLOW_BLUR,
    COMPONENT_UPDATE_WINDOW_GLOW_SIZE, COMPONENT_UPDATE_WINDOW_HERO_HEIGHT,
    COMPONENT_UPDATE_WINDOW_HERO_INSET, COMPONENT_UPDATE_WINDOW_HERO_TOP,
    COMPONENT_UPDATE_WINDOW_HINT_ICON_SIZE, COMPONENT_UPDATE_WINDOW_MELLI_OFFSET,
    COMPONENT_UPDATE_WINDOW_MELLI_SIZE, COMPONENT_UPDATE_WINDOW_NOTES_GAP,
    COMPONENT_UPDATE_WINDOW_NOTES_MAX_HEIGHT, COMPONENT_UPDATE_WINDOW_NOTES_PADDING,
    COMPONENT_UPDATE_WINDOW_NOTES_PADDING_TOP, COMPONENT_UPDATE_WINDOW_NOTES_RADIUS,
    COMPONENT_UPDATE_WINDOW_NOTES_TOP, COMPONENT_UPDATE_WINDOW_PADDING,
    COMPONENT_UPDATE_WINDOW_PILL_HEIGHT, COMPONENT_UPDATE_WINDOW_PILL_PADDING,
    COMPONENT_UPDATE_WINDOW_PROGRESS_DURATION, COMPONENT_UPDATE_WINDOW_PROGRESS_HEIGHT,
    COMPONENT_UPDATE_WINDOW_RADIUS, COMPONENT_UPDATE_WINDOW_SENTENCE_MAX_WIDTH,
    COMPONENT_UPDATE_WINDOW_TAB_DOT_SIZE, COMPONENT_UPDATE_WINDOW_TAB_PADDING_END,
    COMPONENT_UPDATE_WINDOW_TAB_PADDING_START, COMPONENT_UPDATE_WINDOW_TITLE_GAP,
    COMPONENT_UPDATE_WINDOW_WIDTH, DARK_THEME, MOTION_DURATION_BASE, MOTION_EASING_SETTLE,
    MOTION_EASING_STANDARD, SPACE_2XS, SPACE_XS, TYPE_BADGE, TYPE_BODY, TYPE_BODY_SM,
    TYPE_CATEGORY, TYPE_HEADING_LG,
};
use crate::theme::{animation_duration, color, delay, length, theme, window_width_at_default_zoom};

/// The indeterminate installation bar fills between these shares of its track, back and forth.
const PROGRESS_LEAST_FILL: f32 = 0.2;
const PROGRESS_MOST_FILL: f32 = 0.85;

/// What the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateWindowState {
    Ready,
    /// Ready, but a call is on: the update waits for its end.
    WaitingForCall,
    Installing,
}

/// The window's state for `status`; `None` means it has nothing to show and closes.
#[must_use]
pub fn update_window_state(status: &UpdateStatus, is_in_call: bool) -> Option<UpdateWindowState> {
    match status {
        UpdateStatus::Ready(_) if is_in_call => Some(UpdateWindowState::WaitingForCall),
        UpdateStatus::Ready(_) => Some(UpdateWindowState::Ready),
        UpdateStatus::Installing(_) => Some(UpdateWindowState::Installing),
        _ => None,
    }
}

/// The version whose window opens by itself now: each ready version once per process.
#[must_use]
pub fn version_to_announce<'status>(
    status: &'status UpdateStatus,
    announced: Option<&Version>,
) -> Option<&'status Version> {
    match status {
        UpdateStatus::Ready(version) if announced != Some(version) => Some(version),
        _ => None,
    }
}

/// The open window and the last version announced, for the process.
#[derive(Default)]
struct UpdateWindowHost {
    announced: Option<Version>,
    view: Option<Entity<UpdateWindow>>,
}

impl Global for UpdateWindowHost {}

/// Debug builds and tests: the window shows the in-call state without a call.
#[cfg(any(test, debug_assertions))]
struct CallPreview;

#[cfg(any(test, debug_assertions))]
impl Global for CallPreview {}

/// Whether a call holds the update back, as the window shows it.
fn is_call_shown(cx: &App) -> bool {
    #[cfg(any(test, debug_assertions))]
    if cx.has_global::<CallPreview>() {
        return true;
    }
    is_in_call(cx)
}

/// The shell calls this as it draws the main window: the window opens by itself when a version
/// becomes ready, and closes once no update is ready or installing. Returns the window to draw.
pub fn follow_update_status(window: &mut Window, cx: &mut App) -> Option<Entity<UpdateWindow>> {
    let status = self_update(cx)?.read(cx).status().clone();
    let host = cx.default_global::<UpdateWindowHost>();
    if let Some(version) = version_to_announce(&status, host.announced.as_ref()) {
        host.announced = Some(version.clone());
        window.defer(cx, open_update_window);
    }
    let host = cx.default_global::<UpdateWindowHost>();
    if update_window_state(&status, false).is_none() {
        host.view = None;
    }
    host.view.clone()
}

/// Opens the window while an update is ready (the user card's button, or by itself).
pub fn open_update_window(window: &mut Window, cx: &mut App) {
    let Some(self_update) = self_update(cx) else {
        return;
    };
    if !matches!(self_update.read(cx).status(), UpdateStatus::Ready(_))
        || cx.default_global::<UpdateWindowHost>().view.is_some()
    {
        return;
    }
    let view = cx.new(|cx| UpdateWindow::new(self_update, window, cx));
    cx.default_global::<UpdateWindowHost>().view = Some(view);
    window.refresh();
}

pub struct UpdateWindow {
    self_update: Entity<SelfUpdate>,
    container_focus: FocusHandle,
    restart_focus: FocusHandle,
    later_focus: FocusHandle,
    close_focus: FocusHandle,
    opener: Option<FocusHandle>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for UpdateWindow {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("UpdateWindow")
            .finish_non_exhaustive()
    }
}

impl UpdateWindow {
    fn new(self_update: Entity<SelfUpdate>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let opener = window.focused(cx);
        play_interface_sound(InterfaceSound::Open, cx);
        let mut subscriptions = vec![cx.observe_in(
            &self_update,
            window,
            |this: &mut Self, self_update, window, cx| {
                // The buttons go once it installs: focus stays inside the window.
                if matches!(self_update.read(cx).status(), UpdateStatus::Installing(_)) {
                    window.focus(&this.container_focus, cx);
                }
                cx.notify();
            },
        )];
        if let Some(voice) = crate::voice::voice(cx) {
            subscriptions.push(cx.observe(&voice, |_, _, cx| cx.notify()));
        }
        let restart_focus = cx.focus_handle().tab_stop(true);
        let later_focus = cx.focus_handle().tab_stop(true);
        // During a call the main button waits, so focus starts on Later.
        window.focus(
            if is_call_shown(cx) {
                &later_focus
            } else {
                &restart_focus
            },
            cx,
        );
        Self {
            self_update,
            container_focus: cx.focus_handle(),
            restart_focus,
            later_focus,
            close_focus: cx.focus_handle().tab_stop(true),
            opener,
            _subscriptions: subscriptions,
        }
    }

    /// Closes unless installing, giving focus back to the opener first.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(
            self.self_update.read(cx).status(),
            UpdateStatus::Installing(_)
        ) {
            return;
        }
        play_interface_sound(InterfaceSound::Close, cx);
        if let Some(opener) = self.opener.as_ref() {
            window.focus(opener, cx);
        }
        cx.default_global::<UpdateWindowHost>().view = None;
        window.refresh();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
            cx.stop_propagation();
            self.close(window, cx);
        }
    }

    /// Melli on its glow, the close button and the versions.
    fn render_hero(
        &self,
        state: UpdateWindowState,
        version: &Version,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let tokens = theme(cx);
        let words = strings(cx).desktop();
        let glow = color(tokens.component_update_window_glow);
        let glow_blur = length(COMPONENT_UPDATE_WINDOW_GLOW_BLUR).to_pixels(window.rem_size());
        let glow_inset =
            (COMPONENT_UPDATE_WINDOW_MELLI_SIZE - COMPONENT_UPDATE_WINDOW_GLOW_SIZE) / 2.0;
        let melli_state = if state == UpdateWindowState::Installing {
            MelliState::Connecting
        } else {
            MelliState::Notification
        };
        let melli = div()
            .relative()
            .mt(length(COMPONENT_UPDATE_WINDOW_MELLI_OFFSET))
            .size(length(COMPONENT_UPDATE_WINDOW_MELLI_SIZE))
            .child(
                div()
                    .absolute()
                    .left(length(glow_inset))
                    .top(length(glow_inset))
                    .size(length(COMPONENT_UPDATE_WINDOW_GLOW_SIZE))
                    .rounded_full()
                    // Only the blurred shadow shows: a filled core would draw a hard-edged disc.
                    .shadow(vec![BoxShadow {
                        color: glow,
                        offset: point(px(0.0), px(0.0)),
                        blur_radius: glow_blur,
                        spread_radius: glow_blur / 2.0,
                        inset: false,
                    }]),
            )
            .child(Melli::new(
                "update-window-melli",
                melli_state,
                COMPONENT_UPDATE_WINDOW_MELLI_SIZE,
            ));
        let entity = cx.entity();
        let current = mellow_update::current_version().to_string();
        let next = version.to_string();
        let versions = with_type(div(), TYPE_BADGE)
            .id("update-window-versions")
            .aria_label(words.update_window_versions(&current, &next))
            .flex()
            .items_center()
            .gap(length(SPACE_2XS))
            .h(length(COMPONENT_UPDATE_WINDOW_PILL_HEIGHT))
            .px(length(COMPONENT_UPDATE_WINDOW_PILL_PADDING))
            .rounded_full()
            .bg(color(tokens.component_update_window_well))
            .text_color(color(tokens.component_update_window_pill_text))
            .child(current)
            .child("→")
            .child(
                div()
                    .text_color(color(tokens.component_update_window_new_version_text))
                    .child(next),
            );
        let top_row = div()
            .absolute()
            .top(length(COMPONENT_UPDATE_WINDOW_HERO_TOP))
            .left(length(COMPONENT_UPDATE_WINDOW_HERO_INSET))
            .right(length(COMPONENT_UPDATE_WINDOW_HERO_INSET))
            .flex()
            .items_center()
            .justify_between()
            .child(
                IconButton::close("update-window-close", words.update_window_close())
                    .track_focus(&self.close_focus)
                    .on_click(move |window, cx| {
                        entity.update(cx, |this, cx| this.close(window, cx));
                    }),
            )
            .child(versions);
        div()
            .relative()
            .flex_none()
            .h(length(COMPONENT_UPDATE_WINDOW_HERO_HEIGHT))
            .flex()
            .justify_center()
            .items_center()
            .child(melli)
            // Nothing to close or compare while the new version installs.
            .when(state != UpdateWindowState::Installing, |hero| {
                hero.child(top_row)
            })
    }

    /// The release notes under their "What's new" tab; a long list scrolls inside.
    fn render_notes(notes: &ReleaseNotes, cx: &App) -> impl IntoElement + use<> {
        let tokens = theme(cx);
        let words = strings(cx).desktop();
        let well = color(tokens.component_update_window_well);
        let mut list = div()
            .id("update-window-notes")
            .debug_selector(|| "update-window-notes".to_owned())
            .role(Role::List)
            .aria_label(words.update_window_whats_new())
            .min_h_0()
            .max_h(length(COMPONENT_UPDATE_WINDOW_NOTES_MAX_HEIGHT))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(length(COMPONENT_UPDATE_WINDOW_NOTES_GAP))
            .pt(length(COMPONENT_UPDATE_WINDOW_NOTES_PADDING_TOP))
            .px(length(COMPONENT_UPDATE_WINDOW_NOTES_PADDING))
            .pb(length(COMPONENT_UPDATE_WINDOW_NOTES_PADDING))
            .rounded(length(COMPONENT_UPDATE_WINDOW_NOTES_RADIUS))
            .bg(color(tokens.component_update_window_notes_background))
            .when_some(notes.summary.clone(), |list, summary| {
                list.child(
                    with_type(div(), TYPE_BODY)
                        .text_color(color(tokens.component_update_window_notes_summary_text))
                        .child(summary),
                )
            });
        let mut row_count = 0_u64;
        for section in &notes.sections {
            if let Some(heading) = section.heading.clone() {
                row_count += 1;
                list = list.child(
                    with_type(div(), TYPE_CATEGORY)
                        .id(ElementId::NamedInteger(
                            "update-window-heading".into(),
                            row_count,
                        ))
                        .role(Role::Heading)
                        .text_color(color(tokens.component_update_window_notes_heading_text))
                        .child(heading),
                );
            }
            for item in &section.items {
                row_count += 1;
                list = list.child(
                    div()
                        .id(ElementId::NamedInteger(
                            "update-window-item".into(),
                            row_count,
                        ))
                        .role(Role::ListItem)
                        .flex()
                        .items_start()
                        .gap(length(COMPONENT_UPDATE_WINDOW_NOTES_GAP))
                        .child(
                            div()
                                .flex_none()
                                .size(length(COMPONENT_UPDATE_WINDOW_CHIP_SIZE))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(well)
                                .child(icon(
                                    IconName::Star,
                                    COMPONENT_UPDATE_WINDOW_CHIP_ICON_SIZE,
                                    color(tokens.component_update_window_chip_icon),
                                )),
                        )
                        .child(
                            // Centred on the chip's first line.
                            with_type(div(), TYPE_BODY)
                                .flex_1()
                                .min_w_0()
                                .pt(length(SPACE_2XS))
                                .text_color(color(tokens.component_update_window_notes_text))
                                .child(item.clone()),
                        ),
                );
            }
        }
        let tab = notes_tab(words.update_window_whats_new(), cx);
        div()
            .relative()
            .flex_shrink(1.0)
            .min_h_0()
            .flex()
            .flex_col()
            .mt(length(COMPONENT_UPDATE_WINDOW_NOTES_TOP))
            .child(list)
            .child(tab)
    }

    /// Update and restart (or, during a call, its wait) and Later.
    fn render_actions(
        &self,
        state: UpdateWindowState,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let words = strings(cx).desktop();
        let is_waiting = state == UpdateWindowState::WaitingForCall;
        let self_update = self.self_update.clone();
        let entity = cx.entity();
        let restart = Button::new(
            "update-window-restart",
            if is_waiting {
                words.update_window_after_call()
            } else {
                words.update_window_restart()
            },
        )
        .variant(ButtonVariant::Primary)
        .size(ButtonSize::Large)
        .full_width()
        .leading_icon(
            if is_waiting {
                IconName::Phone
            } else {
                IconName::DownloadSimple
            },
            COMPONENT_UPDATE_WINDOW_BUTTON_ICON_SIZE,
        )
        .disabled(is_waiting)
        .debug_selector(if is_waiting {
            "update-window-after-call"
        } else {
            "update-window-restart"
        })
        .track_focus(&self.restart_focus)
        .on_click(move |_, cx| self_update.update(cx, SelfUpdate::restart_to_update));
        let restart = if is_waiting {
            restart
        } else {
            restart.looping_gleam()
        };
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(length(COMPONENT_UPDATE_WINDOW_ACTIONS_GAP))
            .mt(length(COMPONENT_UPDATE_WINDOW_ACTIONS_TOP))
            .child(restart)
            .child(
                Button::new("update-window-later", words.update_window_later())
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Large)
                    .full_width()
                    .debug_selector("update-window-later")
                    .track_focus(&self.later_focus)
                    .on_click(move |window, cx| {
                        entity.update(cx, |this, cx| this.close(window, cx));
                    }),
            )
    }

    /// The indeterminate bar while the new version installs.
    fn render_progress(label: &'static str, cx: &App) -> impl IntoElement + use<> {
        let tokens = theme(cx);
        let fill = div()
            .h_full()
            .rounded_full()
            .bg(color(tokens.component_update_window_progress_fill));
        let middle = f32::midpoint(PROGRESS_LEAST_FILL, PROGRESS_MOST_FILL);
        let fill = if cx.reduce_motion() {
            fill.w(relative(middle)).into_any_element()
        } else {
            let swing = easing(MOTION_EASING_STANDARD);
            fill.with_animation(
                "update-window-progress",
                Animation::new(delay(COMPONENT_UPDATE_WINDOW_PROGRESS_DURATION) * 2)
                    .repeat()
                    .with_max_fps(LOOPING_ANIMATION_FRAMES_PER_SECOND),
                move |fill, elapsed| {
                    // Out and back within one period, eased both ways.
                    let there_and_back = 1.0 - (2.0 * elapsed - 1.0).abs();
                    let share = PROGRESS_LEAST_FILL
                        + (PROGRESS_MOST_FILL - PROGRESS_LEAST_FILL) * swing.sample(there_and_back);
                    fill.w(relative(share))
                },
            )
            .into_any_element()
        };
        div()
            .id("update-window-progress")
            .role(Role::ProgressIndicator)
            .aria_label(label)
            .flex_none()
            .mt(length(COMPONENT_UPDATE_WINDOW_ACTIONS_TOP))
            .h(length(COMPONENT_UPDATE_WINDOW_PROGRESS_HEIGHT))
            .rounded_full()
            .overflow_hidden()
            .bg(color(tokens.component_update_window_progress_track))
            .child(fill)
    }
}

impl Render for UpdateWindow {
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme(cx);
        let words = strings(cx).desktop();
        let self_update = self.self_update.read(cx);
        let status = self_update.status().clone();
        let notes = self_update.release_notes();
        // The host drops the window once nothing is ready or installing: until then, its last face.
        let state = update_window_state(&status, is_call_shown(cx))
            .unwrap_or(UpdateWindowState::Installing);
        let version = match &status {
            UpdateStatus::Ready(version)
            | UpdateStatus::Installing(version)
            | UpdateStatus::Downloading(version) => version.clone(),
            _ => mellow_update::current_version(),
        };
        // A named release announces itself by its name (`**Clear Voice.**` in the changelog).
        let ready_title: SharedString = match notes.as_ref().and_then(|notes| notes.name.as_deref())
        {
            Some(name) => words.update_window_named_title(name).into(),
            None => words.update_window_title().into(),
        };
        let (title, sentence): (SharedString, SharedString) = match state {
            UpdateWindowState::Ready => (ready_title, words.update_window_sentence().into()),
            UpdateWindowState::WaitingForCall => {
                (ready_title, words.update_window_sentence_in_call().into())
            }
            UpdateWindowState::Installing => (
                words.update_window_installing_title().into(),
                words.update_window_installing_sentence().into(),
            ),
        };
        let content_bounds = crate::window_chrome::client_content_bounds(window);
        let width = COMPONENT_UPDATE_WINDOW_WIDTH
            .min(window_width_at_default_zoom(window) - 2.0 * COMPONENT_DIALOG_MARGIN);
        let heading = div()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(length(COMPONENT_UPDATE_WINDOW_TITLE_GAP))
            .text_center()
            .child(
                with_type(div(), TYPE_HEADING_LG)
                    .id("update-window-title")
                    .role(Role::Heading)
                    .text_color(color(tokens.component_update_window_title_text))
                    .child(title.clone()),
            )
            .child(
                with_type(div(), TYPE_BODY)
                    .max_w(length(COMPONENT_UPDATE_WINDOW_SENTENCE_MAX_WIDTH))
                    .text_color(color(tokens.component_update_window_sentence_text))
                    .child(sentence.clone()),
            );
        let hint = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(length(SPACE_XS))
            .text_color(color(tokens.component_update_window_hint_text))
            .child(icon(
                IconName::Clock,
                COMPONENT_UPDATE_WINDOW_HINT_ICON_SIZE,
                color(tokens.component_update_window_hint_text),
            ))
            .child(with_type(div(), TYPE_BODY_SM).child(words.update_window_quit_hint()));
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .px(length(COMPONENT_UPDATE_WINDOW_PADDING))
            .pb(length(COMPONENT_UPDATE_WINDOW_PADDING))
            .child(heading)
            .map(|body| match state {
                UpdateWindowState::Ready => body
                    .when_some(notes.filter(|notes| !notes.is_empty()), |body, notes| {
                        body.child(Self::render_notes(&notes, cx))
                    })
                    .child(self.render_actions(state, cx))
                    .child(div().mt(length(SPACE_XS)).child(hint)),
                UpdateWindowState::WaitingForCall => body.child(self.render_actions(state, cx)),
                UpdateWindowState::Installing => body.child(Self::render_progress(
                    words.update_window_installing_title(),
                    cx,
                )),
            });

        let is_dark = *tokens == DARK_THEME;
        let card = div()
            .id("update-window")
            .role(Role::Dialog)
            .aria_label(title)
            .aria_description(sentence)
            .track_focus(&self.container_focus)
            .tab_group()
            .key_context("UpdateWindow")
            .on_key_down(cx.listener(Self::on_key_down))
            .on_action(cx.listener(|this, _: &FocusNextControl, window, cx| {
                focus_next_inside(&this.container_focus, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusPreviousControl, window, cx| {
                focus_previous_inside(&this.container_focus, window, cx);
            }))
            // Clicks on the card stay on the card; only the scrim closes.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .w(length(width))
            .max_h(length(
                f32::from(content_bounds.size.height) - 2.0 * COMPONENT_DIALOG_MARGIN,
            ))
            .overflow_hidden()
            .rounded(length(COMPONENT_UPDATE_WINDOW_RADIUS))
            .bg(color(tokens.component_update_window_background))
            .shadow(shadow(tokens.elevation_high))
            .when(is_dark, |card| {
                card.border(length(COMPONENT_CONTEXT_MENU_BORDER_WIDTH))
                    .border_color(color(tokens.color_border_divider))
            })
            .child(self.render_hero(state, &version, window, cx))
            .child(body)
            // GPUI cannot scale a box yet, so the card settles in by fading, as a dialog does.
            .with_animation(
                "update-window-enter",
                Animation::new(
                    animation_duration(COMPONENT_DIALOG_ENTER_DURATION, cx)
                        .max(std::time::Duration::from_millis(1)),
                )
                .with_easing(|progress| easing(MOTION_EASING_SETTLE).sample(progress)),
                |card, progress| card.opacity(progress.min(1.0)),
            );

        let scrim = div()
            .id("update-window-scrim")
            .occlude()
            .map(|scrim| crate::window_chrome::sized_to_window_content(scrim, window))
            .flex()
            .items_center()
            .justify_center()
            .bg(color(tokens.component_dialog_scrim))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close(window, cx)),
            )
            .child(card)
            .with_animation(
                "update-window-scrim",
                Animation::new(
                    animation_duration(MOTION_DURATION_BASE, cx)
                        .max(std::time::Duration::from_millis(1)),
                )
                .with_easing(|progress| easing(MOTION_EASING_STANDARD).sample(progress)),
                gpui::Styled::opacity,
            );

        deferred(anchored().position(content_bounds.origin).child(scrim)).with_priority(2)
    }
}

/// The "What's new" tab straddling the notes card's top edge.
fn notes_tab(label: &'static str, cx: &App) -> impl IntoElement + use<> {
    let tokens = theme(cx);
    with_type(div(), TYPE_BADGE)
        .absolute()
        .top(-length(COMPONENT_UPDATE_WINDOW_PILL_HEIGHT / 2.0))
        .left(length(COMPONENT_UPDATE_WINDOW_NOTES_PADDING))
        .flex()
        .items_center()
        .gap(length(SPACE_XS))
        .h(length(COMPONENT_UPDATE_WINDOW_PILL_HEIGHT))
        .pl(length(COMPONENT_UPDATE_WINDOW_TAB_PADDING_START))
        .pr(length(COMPONENT_UPDATE_WINDOW_TAB_PADDING_END))
        .rounded_full()
        .bg(color(tokens.component_update_window_well))
        .text_color(color(tokens.component_update_window_pill_text))
        .child(
            div()
                .flex_none()
                .size(length(COMPONENT_UPDATE_WINDOW_TAB_DOT_SIZE))
                .rounded_full()
                .bg(color(tokens.component_update_window_tab_dot)),
        )
        .child(label)
}

/// Debug builds only: `MELLOW_DEV_UPDATE_WINDOW=ready`, `call` or `installing` shows the window
/// with sample notes, to look at it without a release (`installing` a few seconds after opening).
#[cfg(debug_assertions)]
pub fn preview_from_environment(self_update: &Entity<SelfUpdate>, cx: &mut App) {
    /// The mockup's notes, as the release workflow would sign them.
    const PREVIEW_NOTES: &str = "Profiles and calls get prettier.\n\n### Added\n\
        - A brand new **profile card**: framed banner, a bump under the avatar, a starry wave.\n\
        - Prettier calls: the call's length, and an invitation when you are alone.\n\
        - Melli is livelier: it hops at each message and reacts when you point at it.\n\n\
        ### Fixed\n- Pasting a screenshot, the notification dot and the dock badge \
        ([#412](https://github.com/Paul-Carouge/mellow/pull/412)).\n";
    let Ok(preview) = std::env::var("MELLOW_DEV_UPDATE_WINDOW") else {
        return;
    };
    let mut next = mellow_update::current_version();
    next.minor += 1;
    next.patch = 0;
    if preview == "call" {
        cx.set_global(CallPreview);
    }
    let notes = super::release_notes::parse_release_notes(PREVIEW_NOTES);
    let ready = UpdateStatus::Ready(next.clone());
    self_update.update(cx, |self_update, cx| {
        self_update.show_status_for_preview(ready, Some(notes), cx);
        if preview == "installing" {
            cx.spawn(async move |self_update, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(3))
                    .await;
                let _ = self_update.update(cx, |self_update, cx| {
                    let notes = self_update.release_notes().map(|notes| (*notes).clone());
                    self_update.show_status_for_preview(UpdateStatus::Installing(next), notes, cx);
                });
            })
            .detach();
        }
    });
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, WindowAppearance};

    use super::*;
    use crate::theme::ActiveTheme;

    #[test]
    fn each_ready_version_opens_the_window_once_and_nothing_else_does() {
        let ready = Version::new(0, 55, 0);
        let newer = Version::new(0, 56, 0);
        for quiet in [
            UpdateStatus::Idle,
            UpdateStatus::Checking,
            UpdateStatus::UpToDate,
            UpdateStatus::Downloading(ready.clone()),
            UpdateStatus::Installing(ready.clone()),
            UpdateStatus::Failed(super::super::UpdateProblem::Network),
        ] {
            assert_eq!(version_to_announce(&quiet, None), None, "{quiet:?}");
        }
        let status = UpdateStatus::Ready(ready.clone());
        assert_eq!(version_to_announce(&status, None), Some(&ready));
        assert_eq!(version_to_announce(&status, Some(&ready)), None);
        assert_eq!(
            version_to_announce(&UpdateStatus::Ready(newer.clone()), Some(&ready)),
            Some(&newer)
        );
    }

    #[test]
    fn the_window_shows_the_call_and_the_installation() {
        let version = Version::new(0, 55, 0);
        let ready = UpdateStatus::Ready(version.clone());
        assert_eq!(
            update_window_state(&ready, false),
            Some(UpdateWindowState::Ready)
        );
        assert_eq!(
            update_window_state(&ready, true),
            Some(UpdateWindowState::WaitingForCall)
        );
        assert_eq!(
            update_window_state(&UpdateStatus::Installing(version), true),
            Some(UpdateWindowState::Installing)
        );
        assert_eq!(update_window_state(&UpdateStatus::Checking, false), None);
    }

    struct Host {
        _subscription: Subscription,
    }

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().children(follow_update_status(window, cx))
        }
    }

    #[gpui::test]
    fn during_a_call_the_window_opens_once_and_waits_for_its_end(cx: &mut TestAppContext) {
        let self_update = cx.update(|cx| {
            cx.set_global(ActiveTheme::for_appearance(WindowAppearance::Dark));
            cx.set_global(CallPreview);
            let self_update = cx.new(SelfUpdate::new);
            cx.set_global(super::super::SelfUpdateGlobal(self_update.clone()));
            self_update
        });
        let (_host, cx) = cx.add_window_view(|_, cx| Host {
            _subscription: cx.observe(&self_update, |_, _, cx| cx.notify()),
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("update-window-later").is_none());

        let notes = super::super::release_notes::parse_release_notes("### Added\n- A thing");
        cx.update(|_, cx| {
            self_update.update(cx, |self_update, cx| {
                self_update.show_status_for_preview(
                    UpdateStatus::Ready(Version::new(99, 0, 0)),
                    Some(notes),
                    cx,
                );
            });
        });
        cx.run_until_parked();
        // The in-call face: the main button waits for the call, and the notes are left out.
        assert!(cx.debug_bounds("update-window-later").is_some());
        assert!(cx.debug_bounds("update-window-after-call").is_some());
        assert!(cx.debug_bounds("update-window-restart").is_none());
        assert!(cx.debug_bounds("update-window-notes").is_none());

        // Later closes it, and the same version does not open it again.
        cx.update(|window, cx| {
            let view = cx.default_global::<UpdateWindowHost>().view.clone();
            if let Some(view) = view {
                view.update(cx, |view, cx| view.close(window, cx));
            }
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("update-window-later").is_none());
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(cx.debug_bounds("update-window-later").is_none());
    }
}
