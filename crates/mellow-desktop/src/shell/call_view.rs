//! The call view and the watched screen (`CallView.svelte`, `CallTile.svelte`,
//! `StreamView.svelte`, ADR-0035, ADR-0037), in the conversation sheet's place while the chat
//! stays underneath. The call (the owner's keepsake-photo mockup of 2026-12-07): a head of pills
//! (the place with its live dot, the call's length, then the layout toggles, full screen and
//! Back to the chat), a dark stage under a faint sky of stars with one card per person (nine at
//! most, the others as avatars under them) and a floating dock of round keys closed by "Hang
//! up". The grid is the default; the speaker view puts one person large, the one picked or else
//! whoever talks, over a strip of the others; full screen gives that person the whole window.
//! Alone, one large card says so and offers to invite someone. A shared screen is a tile too; opening it watches
//! it large with its own sound band (mute and volume, apart from the person's voice). Esc leaves
//! full screen first, then goes back to the chat.
//!
//! Pictures come from [`VideoPictures`], which only this view observes; the watch list follows
//! the tiles drawn and their sizes in physical pixels, sent only when it changes.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Bounds, BoxShadow, Context,
    ElementId, Entity, FocusHandle, Focusable, Hsla, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Pixels, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Toggled,
    TransformationMatrix, Window, canvas, div, fill, linear_color_stop, linear_gradient, point,
    prelude::FluentBuilder as _, px, size,
};
use mellow_client_core::interface_sounds::InterfaceSound;
use mellow_client_core::shared_logic::call_view::{
    CallLayout, CallPerson, CallVideo, MAXIMUM_CALL_TILES, WatchedStreamStatus, arrange_call_tiles,
    card_grid_shape_for, featured_person_of, format_call_duration, next_speaker,
    watched_pictures_of, watched_stream_status,
};
use mellow_client_core::shared_logic::context_menus_places::server_menu_facts_of;
use mellow_client_core::shared_logic::format::display_name;
use mellow_client_core::shared_logic::group_conversations::is_group_conversation;
use mellow_client_core::shared_logic::user_settings::UserSettingsSection;
use mellow_client_core::shared_logic::voice_settings::{
    MAXIMUM_VOLUME_PERCENT, MINIMUM_VOLUME_PERCENT,
};
use mellow_protocol::{PublicUser, Snowflake, VideoTileSize, VoiceState};

use super::profile_picture;
use crate::components::{
    Avatar, AvatarPerson, Button, ButtonVariant, GroupAvatar, IconButton, LiveRegion as _,
    RangeBounds, RangeField, avatar_tint, focus_ring, icon, inset_focus_ring, is_focus_visible,
    is_picture_row_pointed_at, polite_live_region, remembered_focus_handle, remembered_hover,
    track_picture_row_pointer, with_type,
};
use crate::i18n::strings;
use crate::interface_sounds::play_interface_sound;
use crate::session::Session;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_BUTTON_HEIGHT, COMPONENT_BUTTON_ICON_SIZE, COMPONENT_CALL_VIEW_ALONE_GAP,
    COMPONENT_CALL_VIEW_AVATAR_SIZE_LARGE, COMPONENT_CALL_VIEW_AVATAR_SIZE_SMALL,
    COMPONENT_CALL_VIEW_CAPTION_GAP, COMPONENT_CALL_VIEW_CAPTION_MIN_HEIGHT,
    COMPONENT_CALL_VIEW_CAPTION_PADDING_BLOCK, COMPONENT_CALL_VIEW_CAPTION_PADDING_INLINE,
    COMPONENT_CALL_VIEW_CARD_LIP_HEIGHT, COMPONENT_CALL_VIEW_CARD_PADDING,
    COMPONENT_CALL_VIEW_CHIP_GAP, COMPONENT_CALL_VIEW_CHIP_HEIGHT,
    COMPONENT_CALL_VIEW_CHIP_ICON_SIZE, COMPONENT_CALL_VIEW_CHIP_LIP_HEIGHT,
    COMPONENT_CALL_VIEW_CHIP_PADDING_END, COMPONENT_CALL_VIEW_CHIP_PADDING_START,
    COMPONENT_CALL_VIEW_CONTROL_GAP, COMPONENT_CALL_VIEW_CONTROL_ICON_SIZE,
    COMPONENT_CALL_VIEW_CONTROL_LIP_HEIGHT, COMPONENT_CALL_VIEW_CONTROL_LIP_HEIGHT_PRESSED,
    COMPONENT_CALL_VIEW_CONTROL_SIZE, COMPONENT_CALL_VIEW_DIVIDER_HEIGHT,
    COMPONENT_CALL_VIEW_DIVIDER_WIDTH, COMPONENT_CALL_VIEW_DOCK_LIP_HEIGHT,
    COMPONENT_CALL_VIEW_DOCK_MARGIN_BLOCK, COMPONENT_CALL_VIEW_DOCK_PADDING,
    COMPONENT_CALL_VIEW_HANG_UP_GAP, COMPONENT_CALL_VIEW_HANG_UP_PADDING_END,
    COMPONENT_CALL_VIEW_HANG_UP_PADDING_START, COMPONENT_CALL_VIEW_HEAD_GAP,
    COMPONENT_CALL_VIEW_HEAD_PADDING_BLOCK, COMPONENT_CALL_VIEW_LABEL_ICON_SIZE,
    COMPONENT_CALL_VIEW_LIVE_DOT_SIZE, COMPONENT_CALL_VIEW_LIVE_HALO_WIDTH,
    COMPONENT_CALL_VIEW_OVERFLOW_AVATAR_SIZE, COMPONENT_CALL_VIEW_PILL_GAP,
    COMPONENT_CALL_VIEW_PILL_HEIGHT, COMPONENT_CALL_VIEW_PILL_ICON_SIZE,
    COMPONENT_CALL_VIEW_PILL_PADDING_INLINE, COMPONENT_CALL_VIEW_SHOT_RADIUS,
    COMPONENT_CALL_VIEW_SHOT_VEIL_END, COMPONENT_CALL_VIEW_SHOT_VEIL_START,
    COMPONENT_CALL_VIEW_SOLO_CARD_MAX_WIDTH, COMPONENT_CALL_VIEW_SPEAKING_BREATH_DURATION,
    COMPONENT_CALL_VIEW_SPEAKING_BREATH_REST, COMPONENT_CALL_VIEW_SPEAKING_GLOW_BLUR,
    COMPONENT_CALL_VIEW_SPEAKING_GLOW_SPREAD, COMPONENT_CALL_VIEW_SPEAKING_OUTLINE_WIDTH,
    COMPONENT_CALL_VIEW_SPEAKING_RING_GAP, COMPONENT_CALL_VIEW_SPEAKING_RING_WIDTH,
    COMPONENT_CALL_VIEW_STAGE_INSET, COMPONENT_CALL_VIEW_STAGE_PADDING,
    COMPONENT_CALL_VIEW_STAGE_RADIUS, COMPONENT_CALL_VIEW_STARS_OPACITY,
    COMPONENT_CALL_VIEW_STARS_TILE_SIZE, COMPONENT_CALL_VIEW_STRIP_TILE_HEIGHT,
    COMPONENT_CALL_VIEW_TILE_GAP, COMPONENT_CALL_VIEW_TILE_RADIUS,
    COMPONENT_CHAT_HEADER_BUTTON_SIZE, COMPONENT_CHAT_HEADER_HEIGHT,
    COMPONENT_CHAT_HEADER_ICON_SIZE, COMPONENT_CHAT_HEADER_PADDING_INLINE,
    COMPONENT_LIVE_BADGE_HEIGHT, COMPONENT_LIVE_BADGE_PADDING_INLINE, COMPONENT_LIVE_BADGE_RADIUS,
    COMPONENT_SHEET_RADIUS, COMPONENT_STREAM_VIEW_AVATAR_SIZE,
    COMPONENT_STREAM_VIEW_ENDED_CLOSE_DELAY, COMPONENT_STREAM_VIEW_SLOW_CONNECT_DELAY,
    COMPONENT_STREAM_VIEW_SOUND_BAR_GAP, COMPONENT_STREAM_VIEW_SOUND_BAR_HEIGHT,
    COMPONENT_STREAM_VIEW_STAGE_INSET, COMPONENT_STREAM_VIEW_STAGE_RADIUS,
    COMPONENT_STREAM_VIEW_VOLUME_WIDTH, SPACE_2XS, SPACE_MD, SPACE_SM, SPACE_XS, TYPE_BADGE,
    TYPE_BODY, TYPE_BODY_SM, TYPE_BUTTON, TYPE_HEADING_MD, TYPE_USER_PANEL_NAME,
};
use crate::theme::{color, length, theme};
use crate::voice::video_view::{VideoFit, VideoPictures, video_view};
use crate::voice::{CameraPhase, ShownPicture, Voice};

/// 16:9, the shape of cameras and of most screens.
const TILE_ASPECT_RATIO: f32 = 16.0 / 9.0;
/// The call's length moves on once a second.
const CALL_LENGTH_TICK: Duration = Duration::from_secs(1);
/// The speaking light's breath runs at most this often: a slow fade needs few frames.
const BREATH_FRAMES_PER_SECOND: f32 = 30.0;
/// The sky's pattern in a tile of `COMPONENT_CALL_VIEW_STARS_TILE_SIZE` (the mockup's 120 px
/// tile): two stars as (centre x, centre y, size), then two dots as (centre x, centre y, radius).
const SKY_STARS: [(f32, f32, f32); 2] = [(20.0, 17.5, 16.0), (86.0, 67.0, 10.0)];
const SKY_DOTS: [(f32, f32, f32); 2] = [(60.0, 100.0, 1.6), (104.0, 18.0, 1.2)];

/// What the call view asks of the shell, which owns the screen picker and the popovers.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CallViewEvent {
    /// The share control: start a share (the picker or the system's dialog), or stop it.
    PressScreenShare,
    /// A right-click on someone else's tile: their volume and "Mute for me", as in a channel.
    OpenPerson {
        user: PublicUser,
        position: gpui::Point<Pixels>,
    },
    /// "Invite someone", alone in the call: the server's invite dialog, or a group's "Add
    /// friends".
    Invite,
    /// The dock's settings key: User settings, Voice.
    OpenVoiceSettings,
}

impl gpui::EventEmitter<CallViewEvent> for CallView {}

/// The call view's state; the shell keeps it while the call or a watched screen shows.
pub(crate) struct CallView {
    session: Entity<Session>,
    voice: Entity<Voice>,
    pictures: Entity<VideoPictures>,
    layout: CallLayout,
    picked_user_id: Option<Snowflake>,
    /// Whoever talked last stays large through silences: history, not a derivation of now.
    speaker_user_id: Option<Snowflake>,
    /// The featured tile or the watched screen fills the window.
    is_fullscreen: bool,
    /// The view put the window in full screen itself, so leaving undoes it; a window the user
    /// had already made full screen stays so.
    has_made_window_fullscreen: bool,
    /// The layout full screen replaced, restored when the watched screen it showed ends.
    layout_before_fullscreen: CallLayout,
    focus: FocusHandle,
    /// The stage's size, measured as it is drawn, for the tiles' sizes.
    stage_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The cameras last asked for, so a frame that changes nothing sends nothing.
    shown_cameras: Vec<ShownPicture>,
    /// The watched screen's size last asked for, in physical pixels.
    shown_stream_size: Option<(u32, u32)>,
    /// The watched screen's picture has not come for a while.
    is_picture_late: bool,
    late_timer: Option<Task<()>>,
    ended_timer: Option<Task<()>>,
    /// The screen these timers are about.
    timed_stream_user_id: Option<Snowflake>,
    /// Draws the call's length again at its next second; set again by each frame, so it stops
    /// while the view is not drawn.
    length_tick: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for CallView {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CallView")
            .field("layout", &self.layout)
            .field("picked_user_id", &self.picked_user_id)
            .field("is_fullscreen", &self.is_fullscreen)
            .finish_non_exhaustive()
    }
}

impl Focusable for CallView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// One tile's look, from the call's state.
#[allow(clippy::struct_excessive_bools)] // Independent marks of one person, read by one tile.
struct TileLook {
    person: PublicUser,
    video: Option<CallVideo>,
    is_own: bool,
    is_speaking: bool,
    is_microphone_off: bool,
    /// The reader turned them off for themselves, or a call does by default (blocked).
    is_muted_for_me: bool,
    is_paused: bool,
    sentence: Option<&'static str>,
    is_sound_off: bool,
    is_small: bool,
    is_in_strip: bool,
    /// The card's width, for its picture's height.
    card_width: f32,
    /// The toggle's name, whether it is on, and whether it watches a screen.
    action_label: SharedString,
    is_pressed: Option<bool>,
}

impl CallView {
    pub(crate) fn new(
        session: Entity<Session>,
        voice: Entity<Voice>,
        cx: &mut Context<Self>,
    ) -> Self {
        let pictures = voice.read(cx).video_pictures();
        let subscriptions = vec![
            cx.observe(&pictures, |_, _, cx| cx.notify()),
            cx.observe(&voice, |_, _, cx| cx.notify()),
            cx.observe(&session, |_, _, cx| cx.notify()),
        ];
        Self {
            session,
            voice,
            pictures,
            layout: CallLayout::Grid,
            picked_user_id: None,
            speaker_user_id: None,
            is_fullscreen: false,
            has_made_window_fullscreen: false,
            layout_before_fullscreen: CallLayout::Grid,
            focus: cx.focus_handle(),
            stage_bounds: Rc::new(Cell::new(None)),
            shown_cameras: Vec::new(),
            shown_stream_size: None,
            is_picture_late: false,
            late_timer: None,
            ended_timer: None,
            timed_stream_user_id: None,
            length_tick: None,
            _subscriptions: subscriptions,
        }
    }

    /// The shell draws a full-screen view over everything else.
    #[must_use]
    pub(crate) fn is_fullscreen(&self) -> bool {
        self.is_fullscreen
    }

    #[must_use]
    #[cfg(test)]
    pub(crate) fn layout(&self) -> CallLayout {
        self.layout
    }

    fn choose_layout(&mut self, layout: CallLayout, cx: &mut Context<Self>) {
        self.layout = layout;
        if layout == CallLayout::Grid {
            self.picked_user_id = None;
            self.is_fullscreen = false;
        }
        cx.notify();
    }

    /// A tile's toggle: puts that person forward in the speaker view, or back.
    pub(crate) fn toggle_picked(&mut self, user_id: Snowflake, cx: &mut Context<Self>) {
        if self.layout == CallLayout::Speaker && self.picked_user_id == Some(user_id) {
            self.picked_user_id = None;
        } else {
            self.layout = CallLayout::Speaker;
            self.picked_user_id = Some(user_id);
        }
        cx.notify();
    }

    /// Full screen: the featured tile or the watched screen fills the window, and the window
    /// the screen.
    pub(crate) fn toggle_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_fullscreen {
            if self.leave_fullscreen() && window.is_fullscreen() {
                window.toggle_fullscreen();
            }
        } else {
            self.is_fullscreen = true;
            self.layout_before_fullscreen = self.layout;
            self.layout = CallLayout::Speaker;
            self.has_made_window_fullscreen = !window.is_fullscreen();
            if self.has_made_window_fullscreen {
                window.toggle_fullscreen();
            }
        }
        cx.notify();
    }

    /// Leaves the view's full screen; `true` when the window must leave its own too.
    fn leave_fullscreen(&mut self) -> bool {
        self.is_fullscreen = false;
        std::mem::take(&mut self.has_made_window_fullscreen)
    }

    /// The view put the window in full screen, so its closing must undo it.
    #[must_use]
    pub(crate) fn has_made_window_fullscreen(&self) -> bool {
        self.has_made_window_fullscreen
    }

    /// Esc: leaves full screen first, then closes the watched screen or the call view.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_fullscreen {
            self.toggle_fullscreen(window, cx);
            return;
        }
        self.close(cx);
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.voice.update(cx, |voice, cx| {
            if voice.watched_stream_user_id().is_some() {
                voice.watch_stream(None, cx);
            } else {
                voice.close_call_view(cx);
            }
        });
    }

    fn person_of(&self, user_id: Snowflake, guild_id: Option<Snowflake>, cx: &App) -> PublicUser {
        let state = self.session.read(cx).state();
        if let Some(conversation_id) = self.voice.read(cx).call_conversation_id() {
            return state
                .current_user_as_public_user()
                .filter(|user| user.id == user_id)
                .unwrap_or_else(|| {
                    crate::calls::words::call_person_of(
                        state.direct_message_channel(conversation_id),
                        user_id,
                        strings(cx),
                    )
                });
        }
        guild_id
            .and_then(|guild_id| {
                state
                    .members(guild_id)
                    .iter()
                    .find(|member| member.user.id == user_id)
                    .map(|member| member.user.clone())
            })
            .or_else(|| {
                state
                    .current_user_as_public_user()
                    .filter(|user| user.id == user_id)
            })
            .unwrap_or_else(|| {
                let someone = strings(cx).voice().someone().to_owned();
                PublicUser {
                    id: user_id,
                    username: someone.clone(),
                    display_name: someone,
                    avatar: None,
                    banner: None,
                }
            })
    }

    /// Sends the cameras shown and their sizes once the frame is drawn (never while drawing).
    fn watch(&mut self, cameras: Vec<ShownPicture>, cx: &mut Context<Self>) {
        if cameras == self.shown_cameras {
            return;
        }
        self.shown_cameras.clone_from(&cameras);
        let voice = self.voice.clone();
        cx.defer(move |cx| voice.update(cx, |voice, cx| voice.watch_cameras(cameras, cx)));
    }

    fn stage_size(&self) -> (f32, f32) {
        self.stage_bounds.get().map_or((0.0, 0.0), |bounds| {
            (f32::from(bounds.size.width), f32::from(bounds.size.height))
        })
    }

    /// Measures the stage as it is drawn; a new size draws again.
    fn stage_probe(&self) -> impl IntoElement + use<> {
        let bounds_cell = Rc::clone(&self.stage_bounds);
        canvas(
            move |bounds, window, _| {
                if bounds_cell.get() != Some(bounds) {
                    bounds_cell.set(Some(bounds));
                    window.refresh();
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full()
    }

    /// Draws the view again when the call's length reaches its next second.
    fn follow_call_length(
        &mut self,
        joined_at: Option<std::time::Instant>,
        cx: &mut Context<Self>,
    ) {
        let Some(joined_at) = joined_at else {
            self.length_tick = None;
            return;
        };
        if self.length_tick.is_some() {
            return;
        }
        let into_second = Duration::from_nanos(u64::from(joined_at.elapsed().subsec_nanos()));
        let wait = CALL_LENGTH_TICK.saturating_sub(into_second);
        self.length_tick = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(wait).await;
            let _ = view.update(cx, |view, cx| {
                view.length_tick = None;
                cx.notify();
            });
        }));
    }
}

/// A card's frame around its 16:9 picture: its padding on both sides, and above with the
/// caption and the lip under.
fn card_chrome() -> (f32, f32) {
    (
        2.0 * COMPONENT_CALL_VIEW_CARD_PADDING,
        COMPONENT_CALL_VIEW_CARD_PADDING
            + COMPONENT_CALL_VIEW_CAPTION_MIN_HEIGHT
            + COMPONENT_CALL_VIEW_CARD_LIP_HEIGHT,
    )
}

/// A card of the speaker view's strip: as wide as its 16:9 picture under the strip's height.
fn strip_card_width() -> f32 {
    (COMPONENT_CALL_VIEW_STRIP_TILE_HEIGHT
        - COMPONENT_CALL_VIEW_CARD_PADDING
        - COMPONENT_CALL_VIEW_CAPTION_MIN_HEIGHT)
        * TILE_ASPECT_RATIO
        + 2.0 * COMPONENT_CALL_VIEW_CARD_PADDING
}

/// Alone: the height of the words and the invitation under the card, with their gaps.
fn alone_words_height(can_invite: bool) -> f32 {
    let words = TYPE_BODY.font_size * TYPE_BODY.line_height + 2.0 * COMPONENT_CALL_VIEW_ALONE_GAP;
    if can_invite {
        words + COMPONENT_BUTTON_HEIGHT
    } else {
        words
    }
}

/// A solid lip under a pill or a card: a shadow without blur, `height` below it.
fn lip(colour: Hsla, height: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: colour,
        offset: point(px(0.0), px(height)),
        blur_radius: px(0.0),
        spread_radius: px(0.0),
        inset: false,
    }]
}

/// The speaking light's strength at `delta` through a breath: full, down to the rest, back up.
fn breath(delta: f32) -> f32 {
    let wave = 0.5 + 0.5 * (delta * std::f32::consts::TAU).cos();
    COMPONENT_CALL_VIEW_SPEAKING_BREATH_REST
        + (1.0 - COMPONENT_CALL_VIEW_SPEAKING_BREATH_REST) * wave
}

/// Lets `element` breathe while someone talks; still under reduced motion.
fn breathing(element: gpui::Div, id: ElementId, cx: &App) -> AnyElement {
    if cx.reduce_motion() {
        return element.into_any_element();
    }
    // One breath goes down and back up: twice the token, which is one way, as the web's
    // `alternate` animation.
    let period = Duration::from_millis(2 * COMPONENT_CALL_VIEW_SPEAKING_BREATH_DURATION.0);
    element
        .with_animation(
            id,
            Animation::new(period)
                .repeat()
                .with_max_fps(BREATH_FRAMES_PER_SECOND),
            |element, delta| element.opacity(breath(delta)),
        )
        .into_any_element()
}

/// The very faint sky of stars behind the cards.
fn star_sky(cx: &App) -> impl IntoElement + use<> {
    let ink = color(theme(cx).component_call_view_stars).opacity(COMPONENT_CALL_VIEW_STARS_OPACITY);
    canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            let tile = COMPONENT_CALL_VIEW_STARS_TILE_SIZE;
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let mut top = 0.0;
            while top < height {
                let mut left = 0.0;
                while left < width {
                    let origin = bounds.origin + point(px(left), px(top));
                    for (x, y, side) in SKY_STARS {
                        let star = Bounds::new(
                            origin + point(px(x - side / 2.0), px(y - side / 2.0)),
                            size(px(side), px(side)),
                        );
                        let _ = window.paint_svg(
                            star,
                            IconName::Star.asset_path().into(),
                            None,
                            TransformationMatrix::unit(),
                            ink,
                            cx,
                        );
                    }
                    for (x, y, radius) in SKY_DOTS {
                        let dot = Bounds::new(
                            origin + point(px(x - radius), px(y - radius)),
                            size(px(2.0 * radius), px(2.0 * radius)),
                        );
                        window.paint_quad(fill(dot, ink).corner_radii(px(radius)));
                    }
                    left += tile;
                }
                top += tile;
            }
        },
    )
    .absolute()
    .inset_0()
}

/// Physical pixels of a tile `width` logical pixels wide, 16:9.
fn shown_picture(user_id: Snowflake, size: VideoTileSize, width: f32, scale: f32) -> ShownPicture {
    // Tile sizes are a few thousand pixels at most.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let to_pixels = |logical: f32| (logical * scale).round().max(1.0) as u32;
    ShownPicture {
        user_id,
        tile_size: size,
        display_width: to_pixels(width),
        display_height: to_pixels(width / TILE_ASPECT_RATIO),
    }
}

/// What tiles need of a voice state, from a voice channel or from a conversation's call (ADR-0062):
/// a call has no voice states, so its participants stand in, with the conversation as their place
/// (never sent anywhere).
pub(crate) fn place_voice_states(
    state: &mellow_client_core::state::ClientState,
    voice: &Voice,
) -> Vec<VoiceState> {
    let Some(channel_id) = voice.channel_id() else {
        return Vec::new();
    };
    if voice.call_conversation_id().is_none() {
        return state.voice_participants(channel_id).cloned().collect();
    }
    state
        .call(channel_id)
        .map(|call| {
            call.participants
                .iter()
                .map(|participant| VoiceState {
                    user_id: participant.user_id,
                    guild_id: channel_id,
                    channel_id,
                    self_mute: participant.self_mute,
                    self_deaf: participant.self_deaf,
                    suppressed: false,
                    join_sound_id: None,
                    self_video: participant.self_video,
                    self_stream: participant.self_stream,
                    video_codec: participant.video_codec,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The people of the call, in join order, you included even before your state comes back.
pub(crate) fn call_people(
    states: &[VoiceState],
    own_user_id: Option<Snowflake>,
) -> Vec<CallPerson> {
    let mut people: Vec<CallPerson> = states.iter().map(CallPerson::of_voice_state).collect();
    if let Some(own_user_id) = own_user_id
        && !people.iter().any(|person| person.user_id == own_user_id)
    {
        people.push(CallPerson {
            user_id: own_user_id,
            video: None,
        });
    }
    people
}

impl Render for CallView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme(cx);
        let watched_stream = self.voice.read(cx).watched_stream_user_id();
        let body = if let Some(user_id) = watched_stream {
            self.watch(Vec::new(), cx);
            self.render_stream(user_id, window, cx)
        } else {
            if self.timed_stream_user_id.is_some() && self.is_fullscreen {
                // The watched screen ended or was closed: its full screen ends with it, as the
                // web's StreamView leaves full screen when it goes away.
                self.layout = self.layout_before_fullscreen;
                if self.leave_fullscreen() {
                    window.defer(cx, |window, _| {
                        if window.is_fullscreen() {
                            window.toggle_fullscreen();
                        }
                    });
                }
            }
            self.cancel_stream_timers();
            self.render_call(window, cx)
        };
        let is_fullscreen = self.is_fullscreen;
        div()
            .id("call-view")
            .track_focus(&self.focus)
            .key_context("CallView")
            .size_full()
            .flex()
            .flex_col()
            .min_w_0()
            .overflow_hidden()
            .bg(color(tokens.component_call_view_background))
            .map(|view| {
                if is_fullscreen {
                    // Over the whole content, it reaches the window's bottom corners: it follows
                    // a floating window's frame (none in full screen, where nothing is rounded).
                    let window_corners =
                        crate::window_chrome::client_frame_inner_corner_radii(window);
                    view.rounded_bl(length(window_corners.bottom_left))
                        .rounded_br(length(window_corners.bottom_right))
                } else {
                    view.rounded(length(COMPONENT_SHEET_RADIUS))
                }
            })
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    view.escape(window, cx);
                }
            }))
            .child(body)
    }
}

impl CallView {
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_call(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tokens = theme(cx);
        let strings = strings(cx);
        let voice = self.voice.read(cx);
        let place = voice.connected_place();
        let toggles = voice.toggles();
        let is_self_speaking = voice.is_self_speaking();
        let is_sharing_screen = voice.is_sharing_screen();
        let joined_at = voice.joined_at();
        let state = self.session.read(cx).state();
        let own_user_id = state.current_user().map(|user| user.id);
        let conversation_id = voice.call_conversation_id();
        let conversation = conversation_id.and_then(|id| state.direct_message_channel(id));
        let channel_name = match conversation {
            Some(conversation) => {
                crate::home::conversation_display_name(conversation, own_user_id, strings)
            }
            None => place
                .and_then(|(_, channel_id)| state.guild_channel(channel_id))
                .map(|channel| channel.name.clone())
                .unwrap_or_default(),
        };
        // The others are rung: their faces and "Ça sonne chez Ada…" instead of your lone tile.
        let ringing = conversation_id
            .filter(|id| {
                state.call_phase(*id) == Some(mellow_client_core::state::CallPhase::Outgoing)
            })
            .and_then(|id| state.call(id))
            .zip(conversation)
            .map(|(call, conversation)| {
                (
                    strings.calls().ringing(&crate::calls::words::ringing_names(
                        call,
                        Some(conversation),
                        strings,
                    )),
                    crate::calls::words::other_people(conversation, own_user_id),
                )
            });
        let states: Vec<VoiceState> = place_voice_states(state, voice);
        let speaking: HashSet<Snowflake> = states
            .iter()
            .map(|voice_state| voice_state.user_id)
            .filter(|user_id| state.is_speaking(*user_id))
            .chain(own_user_id.filter(|_| is_self_speaking))
            .collect();
        let mut people = call_people(&states, own_user_id);
        // Your own share shows at once, before the instance's state comes back (`ownVideo`).
        if is_sharing_screen
            && let Some(own) = people
                .iter_mut()
                .find(|person| Some(person.user_id) == own_user_id)
        {
            own.video = Some(CallVideo::Screen);
        }
        let present: Vec<Snowflake> = people.iter().map(|person| person.user_id).collect();
        self.speaker_user_id = next_speaker(self.speaker_user_id, &speaking, own_user_id, &present);
        let featured = (self.layout == CallLayout::Speaker)
            .then(|| {
                featured_person_of(
                    &people,
                    self.picked_user_id,
                    self.speaker_user_id,
                    own_user_id,
                )
            })
            .flatten();
        let arrangement = arrange_call_tiles(&people, featured, MAXIMUM_CALL_TILES);
        let tiles = arrangement.tiles;
        let is_speaker = self.layout == CallLayout::Speaker;
        let is_fullscreen = self.is_fullscreen;
        let strip_count = if is_speaker && !is_fullscreen {
            tiles.len().saturating_sub(1)
        } else {
            0
        };
        // Alone, one large card says so and offers the invite flow that fits the call: the
        // server's invite dialog where the reader may invite, a group's "Add friends".
        let is_alone = ringing.is_none() && people.len() == 1;
        let can_invite = match (conversation, place) {
            (Some(conversation), _) => is_group_conversation(conversation),
            (None, Some((guild_id, _))) => state.guild(guild_id).is_some_and(|guild| {
                server_menu_facts_of(guild, own_user_id, false).can_invite_people
            }),
            (None, None) => false,
        };
        let (stage_width, stage_height) = self.stage_size();
        let gap = COMPONENT_CALL_VIEW_TILE_GAP;
        let chrome = card_chrome();
        let grid = card_grid_shape_for(tiles.len(), stage_width, stage_height, gap, chrome);
        let featured_height = if strip_count > 0 {
            stage_height - COMPONENT_CALL_VIEW_STRIP_TILE_HEIGHT - gap
        } else {
            stage_height
        };
        let featured_width =
            card_grid_shape_for(1, stage_width, featured_height, 0.0, chrome).tile_width;
        let strip_width = strip_card_width();
        let solo_width = card_grid_shape_for(
            1,
            stage_width,
            stage_height - alone_words_height(can_invite),
            0.0,
            chrome,
        )
        .tile_width
        .min(COMPONENT_CALL_VIEW_SOLO_CARD_MAX_WIDTH);
        let scale = window.scale_factor();
        // The pictures shown, and how large: as `watchedCamerasOf`, with the drawn sizes.
        let first_user_id = tiles.first().map(|person| person.user_id);
        let cameras: Vec<ShownPicture> = watched_pictures_of(&tiles, self.layout, own_user_id)
            .into_iter()
            // Full screen shows the featured tile alone.
            .filter(|picture| !is_fullscreen || Some(picture.user_id) == first_user_id)
            .map(|picture| {
                let is_featured = is_speaker && Some(picture.user_id) == first_user_id;
                let width = if !is_speaker {
                    grid.tile_width
                } else if is_featured {
                    featured_width
                } else {
                    strip_width
                };
                // The picture inside the card's frame.
                shown_picture(picture.user_id, picture.size, width - chrome.0, scale)
            })
            .collect();
        self.watch(cameras, cx);
        self.follow_call_length(joined_at, cx);

        let guild_id = place.map(|(guild_id, _)| guild_id);
        let look_of = |view: &Self,
                       person: &CallPerson,
                       is_small: bool,
                       is_in_strip: bool,
                       card_width: f32,
                       cx: &App| {
            let voice = view.voice.read(cx);
            let is_own = Some(person.user_id) == own_user_id;
            let voice_state = states
                .iter()
                .find(|candidate| candidate.user_id == person.user_id);
            let shown = view.person_of(person.user_id, guild_id, cx);
            let name = display_name(&shown).to_owned();
            let is_undecodable = person.video.is_some()
                && !is_own
                && !Voice::can_show_video_in(voice_state.and_then(|state| state.video_codec));
            let is_microphone_off = if is_own {
                toggles.is_muted()
            } else {
                voice_state.is_some_and(|state| state.self_mute || state.suppressed)
            };
            let is_sound_off = if is_own {
                toggles.is_deafened()
            } else {
                voice_state.is_some_and(|state| state.self_deaf)
            };
            let (action_label, is_pressed) = if person.video == Some(CallVideo::Screen) && !is_own {
                (strings.screen_share().watch(&name), None)
            } else {
                let shown_name = if is_own {
                    strings.call().you(&name)
                } else {
                    name.clone()
                };
                (
                    strings.call().feature(&shown_name),
                    Some(
                        view.layout == CallLayout::Speaker
                            && view.picked_user_id == Some(person.user_id),
                    ),
                )
            };
            TileLook {
                person: shown,
                video: person.video,
                is_own,
                is_speaking: speaking.contains(&person.user_id),
                is_microphone_off,
                is_muted_for_me: !is_own
                    && voice
                        .effective_person_setting(person.user_id, cx)
                        .is_locally_muted,
                is_paused: !is_own && voice.is_video_paused(person.user_id),
                sentence: if is_own && voice.camera_phase() == CameraPhase::Starting {
                    Some(strings.call().starting_camera())
                } else {
                    is_undecodable.then(|| strings.desktop().call_undecodable())
                },
                is_sound_off,
                is_small,
                is_in_strip,
                card_width,
                action_label: action_label.into(),
                is_pressed,
            }
        };

        let tiles_area: AnyElement = if let Some((sentence, faces)) = ringing.clone() {
            Self::render_ringing_stage(sentence, &faces, window, cx)
        } else if is_alone && let Some(person) = tiles.first() {
            let look = look_of(self, person, false, false, solo_width, cx);
            let view = cx.entity().downgrade();
            div()
                .id("call-view-alone")
                .relative()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(length(COMPONENT_CALL_VIEW_ALONE_GAP))
                .child(self.stage_probe())
                .child(
                    div()
                        .id("call-view-grid")
                        .role(Role::List)
                        .aria_label(strings.voice().participants_in(&channel_name))
                        .flex_none()
                        .w(length(solo_width))
                        .child(self.render_tile(&look, window, cx)),
                )
                .child(
                    with_type(div(), TYPE_BODY)
                        .max_w_full()
                        .text_center()
                        .text_color(color(tokens.component_call_view_alone_text))
                        .child(strings.call().alone()),
                )
                .when(can_invite, |alone| {
                    alone.child(
                        Button::new("call-view-invite", strings.call().invite())
                            .variant(ButtonVariant::Primary)
                            .leading_icon(IconName::UserPlus, COMPONENT_BUTTON_ICON_SIZE)
                            .debug_selector("call-view-invite")
                            .on_click(move |_, cx| {
                                let _ = view.update(cx, |_, cx| cx.emit(CallViewEvent::Invite));
                            }),
                    )
                })
                .into_any_element()
        } else if is_speaker {
            let featured_tile = tiles.first().map(|person| {
                let look = look_of(self, person, false, false, featured_width, cx);
                div()
                    .w(length(featured_width))
                    .child(self.render_tile(&look, window, cx))
            });
            let strip: Vec<AnyElement> = if strip_count > 0 {
                tiles[1..]
                    .iter()
                    .map(|person| {
                        let look = look_of(self, person, true, true, strip_width, cx);
                        div()
                            .flex_none()
                            .w(length(strip_width))
                            .child(self.render_tile(&look, window, cx))
                            .into_any_element()
                    })
                    .collect()
            } else {
                Vec::new()
            };
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(length(gap))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(self.stage_probe())
                        .children(featured_tile),
                )
                .when(!strip.is_empty(), |stage| {
                    stage.child(
                        div()
                            .id("call-view-strip")
                            .role(Role::List)
                            .aria_label(strings.voice().participants_in(&channel_name))
                            .flex_none()
                            .flex()
                            .items_start()
                            .justify_center()
                            .gap(length(gap))
                            .pb(length(COMPONENT_CALL_VIEW_CARD_LIP_HEIGHT))
                            .overflow_x_scroll()
                            .children(strip),
                    )
                })
                .into_any_element()
        } else {
            let is_small = tiles.len() > 4;
            let grid_tiles: Vec<AnyElement> = tiles
                .iter()
                .map(|person| {
                    let look = look_of(self, person, is_small, false, grid.tile_width, cx);
                    div()
                        .flex_none()
                        .w(length(grid.tile_width))
                        .child(self.render_tile(&look, window, cx))
                        .into_any_element()
                })
                .collect();
            div()
                .id("call-view-grid")
                .role(Role::List)
                .aria_label(strings.voice().participants_in(&channel_name))
                .relative()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_wrap()
                .content_center()
                .justify_center()
                .gap(length(gap))
                .pb(length(COMPONENT_CALL_VIEW_CARD_LIP_HEIGHT))
                // Names that wrap make a card taller than planned: the grid scrolls, never clips.
                .overflow_y_scroll()
                .child(self.stage_probe())
                .children(grid_tiles)
                .into_any_element()
        };

        let overflow: Vec<AnyElement> = arrangement
            .overflow
            .iter()
            .map(|person| {
                let shown = self.person_of(person.user_id, guild_id, cx);
                let row_id = ElementId::from(("call-overflow", person.user_id.raw()));
                let is_row_pointed_at = is_picture_row_pointed_at(&row_id, cx);
                let picture = shown.avatar.map(|image| {
                    profile_picture(
                        image,
                        COMPONENT_CALL_VIEW_OVERFLOW_AVATAR_SIZE,
                        is_row_pointed_at,
                        window,
                        cx,
                    )
                });
                let is_speaking = speaking.contains(&person.user_id);
                track_picture_row_pointer(div().id(row_id.clone()), row_id, window)
                    .role(Role::ListItem)
                    .aria_label(SharedString::from(display_name(&shown).to_owned()))
                    .rounded_full()
                    .when(is_speaking, |avatar| {
                        avatar
                            .border(length(COMPONENT_CALL_VIEW_SPEAKING_RING_WIDTH))
                            .border_color(color(tokens.component_call_view_speaking_ring))
                    })
                    .child(Avatar::new(
                        AvatarPerson::from_user(&shown, picture),
                        COMPONENT_CALL_VIEW_OVERFLOW_AVATAR_SIZE,
                    ))
                    .into_any_element()
            })
            .collect();
        let overflow_count = i64::try_from(overflow.len()).unwrap_or(i64::MAX);

        let is_call = conversation_id.is_some();
        let call_length = joined_at.map(|joined_at| format_call_duration(joined_at.elapsed()));
        let header = self.render_call_head(
            is_call,
            channel_name.clone().into(),
            call_length,
            // Nothing to lay out while the others are rung.
            ringing.is_none(),
            cx,
        );
        let stage_box = div()
            .relative()
            .when(!is_fullscreen, |stage| {
                stage
                    .mx(length(COMPONENT_CALL_VIEW_STAGE_INSET))
                    .rounded(length(COMPONENT_CALL_VIEW_STAGE_RADIUS))
            })
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(length(gap))
            .overflow_hidden()
            .bg(color(tokens.component_call_view_stage))
            .p(length(COMPONENT_CALL_VIEW_STAGE_PADDING))
            .child(star_sky(cx))
            .child(tiles_area)
            .when(!overflow.is_empty(), |stage| {
                stage.child(
                    div()
                        .id("call-view-overflow")
                        .role(Role::List)
                        .aria_label(strings.call().overflow(overflow_count))
                        .flex_none()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_center()
                        .gap(length(SPACE_XS))
                        .children(overflow),
                )
            });
        div()
            .id("call-view-content")
            .role(Role::Region)
            .aria_label(if is_call {
                strings.calls().call_with(&channel_name)
            } else {
                strings.call().view_of(if channel_name.is_empty() {
                    strings.voice().voice_channel()
                } else {
                    &channel_name
                })
            })
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(stage_box)
            .when(!is_fullscreen, |view| {
                view.child(self.render_controls(toggles.is_muted(), window, cx))
            })
            .into_any_element()
    }

    /// While the reader's call rings the others: their faces, still (only Melli loops), and the
    /// words, read out.
    fn render_ringing_stage(
        sentence: String,
        faces: &[PublicUser],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let people: Vec<AvatarPerson> = faces
            .iter()
            .map(|person| {
                let picture = person.avatar.map(|image| {
                    profile_picture(
                        image,
                        COMPONENT_CALL_VIEW_AVATAR_SIZE_LARGE,
                        true,
                        window,
                        cx,
                    )
                });
                AvatarPerson::from_user(person, picture)
            })
            .collect();
        let face = if people.len() == 1 {
            people.into_iter().next().map(|person| {
                Avatar::new(person, COMPONENT_CALL_VIEW_AVATAR_SIZE_LARGE).into_any_element()
            })
        } else {
            Some(
                GroupAvatar::new(
                    people,
                    COMPONENT_CALL_VIEW_AVATAR_SIZE_LARGE,
                    color(tokens.component_call_view_stage),
                )
                .into_any_element(),
            )
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(length(SPACE_MD))
            .text_color(color(tokens.component_call_view_tile_text))
            .children(face)
            .child(
                with_type(div(), TYPE_HEADING_MD)
                    .id("call-view-ringing")
                    .live_polite(SharedString::from(sentence.clone()))
                    .max_w_full()
                    .px(length(SPACE_MD))
                    .child(sentence),
            )
            .into_any_element()
    }

    /// The call's head: its pills (the place with its live dot, the call's length), wrapping
    /// among themselves, then the layout toggles, full screen and Back to the chat.
    fn render_call_head(
        &mut self,
        is_call: bool,
        place_name: SharedString,
        call_length: Option<String>,
        has_layout_toggles: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let strings = strings(cx);
        let chip_ink = color(tokens.component_call_view_chip_text);
        let chip = || {
            with_type(div(), TYPE_BUTTON)
                .flex_none()
                .max_w_full()
                .min_h(length(COMPONENT_CALL_VIEW_CHIP_HEIGHT))
                .pl(length(COMPONENT_CALL_VIEW_CHIP_PADDING_START))
                .pr(length(COMPONENT_CALL_VIEW_CHIP_PADDING_END))
                .flex()
                .items_center()
                .gap(length(COMPONENT_CALL_VIEW_CHIP_GAP))
                .rounded_full()
                .bg(color(tokens.component_call_view_chip_background))
                .text_color(chip_ink)
                .shadow(lip(
                    color(tokens.component_call_view_chip_lip),
                    COMPONENT_CALL_VIEW_CHIP_LIP_HEIGHT,
                ))
        };
        let live_dot = div()
            .flex_none()
            .size(length(COMPONENT_CALL_VIEW_LIVE_DOT_SIZE))
            .rounded_full()
            .bg(color(tokens.component_call_view_live_dot))
            .shadow(vec![BoxShadow {
                color: color(tokens.component_call_view_live_halo),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(0.0),
                spread_radius: px(COMPONENT_CALL_VIEW_LIVE_HALO_WIDTH),
                inset: false,
            }]);
        let title: SharedString = if is_call {
            strings.calls().call_with(&place_name).into()
        } else {
            place_name.clone()
        };
        let place_chip = chip()
            .id("call-view-title")
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(title)
            .child(live_dot)
            .child(icon(
                if is_call {
                    IconName::PhoneCall
                } else {
                    IconName::SpeakerHigh
                },
                COMPONENT_CALL_VIEW_CHIP_ICON_SIZE,
                chip_ink,
            ))
            .child(div().min_w_0().child(place_name));
        let length_chip = call_length.map(|time| {
            chip()
                .id("call-view-length")
                .debug_selector(|| "call-view-length".to_owned())
                .aria_label(SharedString::from(strings.call().length(&time)))
                .child(icon(
                    IconName::Clock,
                    COMPONENT_CALL_VIEW_CHIP_ICON_SIZE,
                    chip_ink,
                ))
                .child(time)
        });
        let actions = self.render_header(
            div().into_any_element(),
            SharedString::default(),
            None,
            has_layout_toggles,
            cx,
        );
        div()
            .flex_none()
            .min_h(length(COMPONENT_CHAT_HEADER_HEIGHT))
            .py(length(COMPONENT_CALL_VIEW_HEAD_PADDING_BLOCK))
            .pl(length(COMPONENT_CHAT_HEADER_PADDING_INLINE))
            .flex()
            .items_center()
            .gap(length(COMPONENT_CALL_VIEW_HEAD_GAP))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(length(COMPONENT_CALL_VIEW_HEAD_GAP))
                    .child(place_chip)
                    .children(length_chip),
            )
            .child(actions)
            .into_any_element()
    }

    /// The chat header's grammar: a leading mark, the title, then the actions. Without a title
    /// (the call's head), only the actions.
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_header(
        &mut self,
        leading: AnyElement,
        title: SharedString,
        live_chip: Option<AnyElement>,
        has_layout_toggles: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let strings = strings(cx);
        let entity = cx.entity();
        let header_button = |id: &'static str, icon_name: IconName, label: &'static str| {
            IconButton::new(id, icon_name, label).sizes(
                COMPONENT_CHAT_HEADER_BUTTON_SIZE,
                COMPONENT_CHAT_HEADER_ICON_SIZE,
            )
        };
        let layout = self.layout;
        let fullscreen_label = if self.is_fullscreen {
            strings.screen_share().exit_fullscreen()
        } else {
            strings.screen_share().fullscreen()
        };
        let fullscreen_icon = if self.is_fullscreen {
            IconName::CornersIn
        } else {
            IconName::CornersOut
        };
        let close_label = if self.voice.read(cx).watched_stream_user_id().is_some() {
            strings.screen_share().close()
        } else {
            strings.call().close()
        };
        let grid_entity = entity.clone();
        let speaker_entity = entity.clone();
        let fullscreen_entity = entity.clone();
        let has_title = !title.is_empty();
        div()
            .flex_none()
            .h(length(COMPONENT_CHAT_HEADER_HEIGHT))
            .when(has_title, |header| {
                header.pl(length(COMPONENT_CHAT_HEADER_PADDING_INLINE))
            })
            .pr(length(SPACE_XS))
            .flex()
            .items_center()
            .gap(length(SPACE_XS))
            .when(has_title, |header| {
                header
                    .child(leading)
                    .child(
                        with_type(div(), TYPE_HEADING_MD)
                            .id("call-view-title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .min_w_0()
                            .truncate()
                            .text_color(color(tokens.component_chat_header_name_text))
                            .child(title),
                    )
                    .children(live_chip)
                    .child(div().flex_1())
            })
            .when(has_layout_toggles && !self.is_fullscreen, |header| {
                header.child(
                    div()
                        .id("call-view-layout")
                        .role(Role::Group)
                        .aria_label(strings.call().layout())
                        .flex()
                        .gap(length(SPACE_2XS))
                        .child(
                            header_button(
                                "call-layout-grid",
                                IconName::SquaresFour,
                                strings.call().grid(),
                            )
                            .toggled(layout == CallLayout::Grid)
                            .on_click(move |_, cx| {
                                grid_entity.update(cx, |view, cx| {
                                    view.choose_layout(CallLayout::Grid, cx);
                                });
                            }),
                        )
                        .child(
                            header_button(
                                "call-layout-speaker",
                                IconName::UserFocus,
                                strings.call().speaker(),
                            )
                            .toggled(layout == CallLayout::Speaker)
                            .on_click(move |_, cx| {
                                speaker_entity.update(cx, |view, cx| {
                                    view.choose_layout(CallLayout::Speaker, cx);
                                });
                            }),
                        ),
                )
            })
            .child(
                header_button("call-view-fullscreen", fullscreen_icon, fullscreen_label)
                    .when(self.is_fullscreen, |button| button.key_shortcuts("Escape"))
                    .on_click(move |window, cx| {
                        fullscreen_entity.update(cx, |view, cx| view.toggle_fullscreen(window, cx));
                    }),
            )
            .when(!self.is_fullscreen, |header| {
                header.child(
                    header_button("call-view-close", IconName::X, close_label)
                        .key_shortcuts("Escape")
                        .on_click(move |_, cx| entity.update(cx, Self::close)),
                )
            })
            .into_any_element()
    }

    /// The call's own controls: a floating pill of round keys (microphone, camera, screen,
    /// then settings) closed by the red "Hang up".
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_controls(
        &self,
        is_muted: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let strings = strings(cx);
        let microphone_voice = self.voice.downgrade();
        let leave_voice = self.voice.downgrade();
        let camera_voice = self.voice.downgrade();
        let (camera_phase, can_use_camera, can_share_screen, is_sharing_screen) = {
            let voice = self.voice.read(cx);
            (
                voice.camera_phase(),
                voice.camera_block(cx).is_none(),
                voice.can_share_screen(),
                voice.is_sharing_screen(),
            )
        };
        let view = cx.entity().downgrade();
        let settings_view = view.clone();
        let camera_words = strings.camera();
        let microphone_words = strings.user_card();
        let mut keys = vec![dock_key(
            &DockKey {
                id: "call-control-microphone",
                icon: if is_muted {
                    IconName::MicrophoneSlash
                } else {
                    IconName::Microphone
                },
                label: microphone_words.mute_microphone(),
                tooltip: if is_muted {
                    microphone_words.unmute_microphone()
                } else {
                    microphone_words.mute_microphone()
                },
                words: None,
                tone: if is_muted {
                    KeyTone::Off
                } else {
                    KeyTone::Rest
                },
                is_pressed: Some(is_muted),
            },
            move |_, cx| {
                let _ = microphone_voice.update(cx, Voice::toggle_microphone);
            },
            window,
            cx,
        )];
        // As on the web: shown while the camera can be turned on, or to turn it off.
        if can_use_camera || camera_phase != CameraPhase::Off {
            let label = match camera_phase {
                CameraPhase::Starting => camera_words.starting(),
                CameraPhase::On => camera_words.turn_off(),
                CameraPhase::Off => camera_words.turn_on(),
            };
            keys.push(dock_key(
                &DockKey {
                    id: "call-control-camera",
                    icon: if camera_phase == CameraPhase::Off {
                        IconName::VideoCameraSlash
                    } else {
                        IconName::VideoCamera
                    },
                    label,
                    tooltip: label,
                    words: None,
                    tone: if camera_phase == CameraPhase::Off {
                        KeyTone::Off
                    } else {
                        KeyTone::On
                    },
                    is_pressed: Some(camera_phase != CameraPhase::Off),
                },
                move |_, cx| {
                    let _ = camera_voice.update(cx, Voice::toggle_camera);
                },
                window,
                cx,
            ));
        }
        // As on the web: shown while a share can start, or to stop it.
        if can_share_screen || is_sharing_screen {
            let label = if is_sharing_screen {
                strings.screen_share().stop()
            } else {
                strings.call().share_screen()
            };
            keys.push(dock_key(
                &DockKey {
                    id: "call-control-screen-share",
                    icon: IconName::MonitorArrowUp,
                    label,
                    tooltip: label,
                    words: None,
                    tone: if is_sharing_screen {
                        KeyTone::On
                    } else {
                        KeyTone::Rest
                    },
                    is_pressed: Some(is_sharing_screen),
                },
                move |_, cx| {
                    let _ = view.update(cx, |_, cx| cx.emit(CallViewEvent::PressScreenShare));
                },
                window,
                cx,
            ));
        }
        keys.push(
            div()
                .flex_none()
                .w(length(COMPONENT_CALL_VIEW_DIVIDER_WIDTH))
                .h(length(COMPONENT_CALL_VIEW_DIVIDER_HEIGHT))
                .rounded_full()
                .bg(color(tokens.component_call_view_divider))
                .into_any_element(),
        );
        keys.push(dock_key(
            &DockKey {
                id: "call-control-settings",
                icon: IconName::GearSix,
                label: strings.call().voice_settings(),
                tooltip: strings.call().voice_settings(),
                words: None,
                tone: KeyTone::Rest,
                is_pressed: None,
            },
            move |_, cx| {
                let _ = settings_view.update(cx, |_, cx| cx.emit(CallViewEvent::OpenVoiceSettings));
            },
            window,
            cx,
        ));
        keys.push(dock_key(
            &DockKey {
                id: "call-control-leave",
                icon: IconName::PhoneDisconnect,
                label: strings.calls().hang_up(),
                tooltip: strings.calls().hang_up(),
                words: Some(strings.calls().hang_up()),
                tone: KeyTone::HangUp,
                is_pressed: None,
            },
            move |_, cx| {
                let _ = leave_voice.update(cx, Voice::leave);
            },
            window,
            cx,
        ));
        let dock = div()
            .id("call-view-controls")
            .role(Role::Group)
            .aria_label(strings.call().controls())
            .max_w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_center()
            .gap(length(COMPONENT_CALL_VIEW_CONTROL_GAP))
            .p(length(COMPONENT_CALL_VIEW_DOCK_PADDING))
            .rounded_full()
            .bg(color(tokens.component_call_view_dock_background))
            .shadow(lip(
                color(tokens.component_call_view_chip_lip),
                COMPONENT_CALL_VIEW_DOCK_LIP_HEIGHT,
            ))
            .children(keys);
        div()
            .flex_none()
            .flex()
            .justify_center()
            .px(length(COMPONENT_CALL_VIEW_STAGE_INSET))
            .pt(length(COMPONENT_CALL_VIEW_DOCK_MARGIN_BLOCK))
            .pb(length(
                COMPONENT_CALL_VIEW_DOCK_MARGIN_BLOCK + COMPONENT_CALL_VIEW_DOCK_LIP_HEIGHT,
            ))
            .child(dock)
            .into_any_element()
    }

    /// One person's card, a keepsake photo standing on its lip: their picture in a rounded
    /// frame (a camera cropped, a screen letterboxed), else their avatar on a veil of their
    /// avatar tint with a sentence; under it, their name and state pills. Whoever talks gets an
    /// apricot ring around the avatar and an apricot outline, whose light breathes. The whole
    /// card is one toggle.
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_tile(
        &self,
        look: &TileLook,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let strings = strings(cx);
        let user_id = look.person.id;
        let picture = if look.is_own {
            // Your camera, mirrored as on the web; never your shared screen.
            (look.video == Some(CallVideo::Camera))
                .then(|| self.pictures.read(cx).own_camera().cloned())
                .flatten()
        } else if look.is_paused {
            None
        } else {
            self.pictures.read(cx).picture(user_id).cloned()
        };
        let name = display_name(&look.person).to_owned();
        let shown_name = if look.is_own {
            strings.call().you(&name)
        } else {
            name
        };
        let sentence = if look.is_paused {
            Some(strings.call().paused())
        } else {
            look.sentence
        };
        let pills: Vec<(IconName, &str)> = [
            (
                look.is_sound_off,
                IconName::SpeakerSlash,
                strings.voice().sound_off(),
            ),
            (
                look.is_microphone_off && !look.is_sound_off,
                IconName::MicrophoneSlash,
                strings.voice().microphone_off(),
            ),
            (
                look.is_muted_for_me,
                IconName::SpeakerX,
                strings.voice().muted_for_you(),
            ),
            (
                look.video == Some(CallVideo::Camera),
                IconName::VideoCamera,
                strings.camera().camera_on(),
            ),
            (
                look.video == Some(CallVideo::Screen),
                IconName::MonitorArrowUp,
                strings.screen_share().shares_screen(),
            ),
            (look.is_paused, IconName::WifiSlash, strings.call().paused()),
        ]
        .into_iter()
        .filter_map(|(is_shown, icon_name, word)| is_shown.then_some((icon_name, word)))
        .collect();
        let description = std::iter::once(shown_name.as_str())
            .chain(pills.iter().map(|(_, word)| *word))
            .collect::<Vec<_>>()
            .join(", ");
        let id = gpui::ElementId::from(("call-tile", user_id.raw()));
        let focus_handle = remembered_focus_handle(&id, window, cx);
        let is_ring_shown = is_focus_visible(&focus_handle, window);
        let avatar_size = if look.is_small {
            COMPONENT_CALL_VIEW_AVATAR_SIZE_SMALL
        } else {
            COMPONENT_CALL_VIEW_AVATAR_SIZE_LARGE
        };
        let is_tile_active =
            is_picture_row_pointed_at(&id, cx) || focus_handle.contains_focused(window, cx);
        let avatar_picture = look
            .person
            .avatar
            .map(|image| profile_picture(image, avatar_size, is_tile_active, window, cx));
        let avatar_person = AvatarPerson::from_user(&look.person, avatar_picture);
        let tint = avatar_tint(tokens, avatar_person.tint_number);
        let is_screen = look.video == Some(CallVideo::Screen);
        let entity = cx.entity();
        let voice = self.voice.downgrade();
        let watches_screen = is_screen && !look.is_own;
        let ink = color(tokens.component_call_view_tile_text);
        let ring = color(tokens.component_call_view_speaking_ring);
        let card_colour = color(tokens.component_call_view_tile_background);
        let shot_height =
            (look.card_width - 2.0 * COMPONENT_CALL_VIEW_CARD_PADDING).max(0.0) / TILE_ASPECT_RATIO;
        let is_speaking = look.is_speaking;
        let ring_gap = COMPONENT_CALL_VIEW_SPEAKING_RING_GAP;
        let ring_reach = ring_gap + COMPONENT_CALL_VIEW_SPEAKING_RING_WIDTH;
        // The avatar, ringed in apricot (cut from the card's colour) with a soft light while
        // they talk.
        let face =
            div()
                .relative()
                .flex_none()
                .rounded_full()
                .when(is_speaking, |face| {
                    face.child(breathing(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded_full()
                            .shadow(vec![BoxShadow {
                                color: color(tokens.component_call_view_speaking_glow),
                                offset: point(px(0.0), px(0.0)),
                                blur_radius: px(COMPONENT_CALL_VIEW_SPEAKING_GLOW_BLUR),
                                spread_radius: px(
                                    ring_reach + COMPONENT_CALL_VIEW_SPEAKING_GLOW_SPREAD
                                ),
                                inset: false,
                            }]),
                        gpui::ElementId::from(("call-face-breath", user_id.raw())),
                        cx,
                    ))
                    .child(div().absolute().inset_0().rounded_full().shadow(vec![
                        BoxShadow {
                            color: ring,
                            offset: point(px(0.0), px(0.0)),
                            blur_radius: px(0.0),
                            spread_radius: px(ring_reach),
                            inset: false,
                        },
                        BoxShadow {
                            color: card_colour,
                            offset: point(px(0.0), px(0.0)),
                            blur_radius: px(0.0),
                            spread_radius: px(ring_gap),
                            inset: false,
                        },
                    ]))
                })
                .child(Avatar::new(avatar_person, avatar_size));
        let shot = div()
            .relative()
            .flex_none()
            .w_full()
            .h(length(shot_height))
            .overflow_hidden()
            .rounded(length(COMPONENT_CALL_VIEW_SHOT_RADIUS))
            .bg(color(tokens.component_call_view_shot_background))
            .when_some(picture.as_ref(), |shot, picture| {
                shot.child(
                    div()
                        .debug_selector(move || format!("call-picture-{}", user_id.raw()))
                        .absolute()
                        .inset_0()
                        .child(
                            video_view(
                                picture,
                                if is_screen {
                                    VideoFit::Contain
                                } else {
                                    VideoFit::Cover
                                },
                            )
                            .rounded(length(COMPONENT_CALL_VIEW_SHOT_RADIUS)),
                        ),
                )
            })
            .when(picture.is_none(), |shot| {
                shot.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(length(SPACE_XS))
                        .p(length(SPACE_XS))
                        .rounded(length(COMPONENT_CALL_VIEW_SHOT_RADIUS))
                        .bg(linear_gradient(
                            160.0,
                            linear_color_stop(
                                tint.opacity(COMPONENT_CALL_VIEW_SHOT_VEIL_START),
                                0.0,
                            ),
                            linear_color_stop(tint.opacity(COMPONENT_CALL_VIEW_SHOT_VEIL_END), 1.0),
                        ))
                        .child(face)
                        .when_some(sentence.filter(|_| !look.is_in_strip), |stage, sentence| {
                            let is_paused = look.is_paused;
                            stage.child(
                                with_type(div(), TYPE_BODY_SM)
                                    .debug_selector(move || {
                                        let kind = if is_paused { "paused" } else { "sentence" };
                                        format!("call-{kind}-{}", user_id.raw())
                                    })
                                    .flex()
                                    .items_center()
                                    .gap(length(SPACE_2XS))
                                    .text_center()
                                    .when(look.is_paused, |line| {
                                        line.child(icon(
                                            IconName::WifiSlash,
                                            COMPONENT_CALL_VIEW_LABEL_ICON_SIZE,
                                            ink,
                                        ))
                                    })
                                    .child(sentence),
                            )
                        }),
                )
            })
            .when(is_screen, |shot| {
                shot.child(
                    div()
                        .absolute()
                        .top(length(SPACE_XS))
                        .left(length(SPACE_XS))
                        .child(live_chip(strings.screen_share().live(), cx)),
                )
            });
        let pill_ink = color(tokens.component_call_view_pill_text);
        let pill_fill = color(tokens.component_call_view_pill_background);
        let is_small = look.is_small;
        let pill_row = (!pills.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap(length(COMPONENT_CALL_VIEW_PILL_GAP))
                .children(pills.iter().map(|(icon_name, word)| {
                    with_type(div(), TYPE_BADGE)
                        .flex_none()
                        .h(length(COMPONENT_CALL_VIEW_PILL_HEIGHT))
                        .map(|pill| {
                            // Small cards: the icon alone; its words stay in the description.
                            if is_small {
                                pill.w(length(COMPONENT_CALL_VIEW_PILL_HEIGHT))
                            } else {
                                pill.px(length(COMPONENT_CALL_VIEW_PILL_PADDING_INLINE))
                            }
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(length(COMPONENT_CALL_VIEW_PILL_GAP))
                        .rounded_full()
                        .bg(pill_fill)
                        .text_color(pill_ink)
                        .whitespace_nowrap()
                        .child(icon(
                            *icon_name,
                            COMPONENT_CALL_VIEW_PILL_ICON_SIZE,
                            pill_ink,
                        ))
                        .when(!is_small, |pill| pill.child(*word))
                }))
        });
        let caption = div()
            .min_h(length(COMPONENT_CALL_VIEW_CAPTION_MIN_HEIGHT))
            .px(length(COMPONENT_CALL_VIEW_CAPTION_PADDING_INLINE))
            .py(length(COMPONENT_CALL_VIEW_CAPTION_PADDING_BLOCK))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x(length(COMPONENT_CALL_VIEW_CAPTION_GAP))
            .gap_y(length(COMPONENT_CALL_VIEW_PILL_GAP))
            .child(
                with_type(div(), TYPE_USER_PANEL_NAME)
                    .min_w_0()
                    .text_color(ink)
                    .child(shown_name),
            )
            .children(pill_row);
        track_picture_row_pointer(div().id(id.clone()), id, window)
            .debug_selector(move || format!("call-tile-{}", user_id.raw()))
            .role(Role::Button)
            .aria_label(look.action_label.clone())
            .aria_description(SharedString::from(description))
            .when_some(look.is_pressed, |tile, is_pressed| {
                tile.aria_toggled(if is_pressed {
                    Toggled::True
                } else {
                    Toggled::False
                })
            })
            .track_focus(&focus_handle)
            .cursor_pointer()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .px(length(COMPONENT_CALL_VIEW_CARD_PADDING))
            .pt(length(COMPONENT_CALL_VIEW_CARD_PADDING))
            .rounded(length(COMPONENT_CALL_VIEW_TILE_RADIUS))
            .bg(card_colour)
            .shadow(lip(
                color(tokens.component_call_view_card_lip),
                COMPONENT_CALL_VIEW_CARD_LIP_HEIGHT,
            ))
            .text_color(ink)
            .tooltip({
                let label = look.action_label.clone();
                move |_, cx| crate::components::Tooltip::view(label.clone(), cx)
            })
            .tooltip_show_delay(crate::components::Tooltip::show_delay())
            .when(!look.is_own, |tile| {
                let user = look.person.clone();
                let opener = cx.entity().downgrade();
                tile.on_mouse_down(gpui::MouseButton::Right, move |event, _, cx| {
                    cx.stop_propagation();
                    let user = user.clone();
                    let position = event.position;
                    let _ = opener.update(cx, |_, cx| {
                        cx.emit(CallViewEvent::OpenPerson { user, position });
                    });
                })
            })
            .on_click(move |_, window, cx| {
                if watches_screen {
                    let _ = voice.update(cx, |voice, cx| voice.watch_stream(Some(user_id), cx));
                } else {
                    entity.update(cx, |view, cx| view.toggle_picked(user_id, cx));
                }
                // The tile may move (to the large place, or back to the strip): focus follows
                // it through its remembered handle.
                window.refresh();
            })
            .child(shot)
            .child(caption)
            .when(is_speaking, |tile| {
                // The apricot outline, inside the edge so nothing shifts; it breathes.
                tile.child(breathing(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(length(COMPONENT_CALL_VIEW_TILE_RADIUS))
                        .border(length(COMPONENT_CALL_VIEW_SPEAKING_OUTLINE_WIDTH))
                        .border_color(ring),
                    gpui::ElementId::from(("call-tile-breath", user_id.raw())),
                    cx,
                ))
            })
            .when(is_ring_shown, |tile| {
                tile.child(inset_focus_ring(COMPONENT_CALL_VIEW_TILE_RADIUS, cx))
            })
            .into_any_element()
    }

    fn cancel_stream_timers(&mut self) {
        self.late_timer = None;
        self.ended_timer = None;
        self.is_picture_late = false;
        self.timed_stream_user_id = None;
        self.shown_stream_size = None;
    }

    /// A shared screen watched large, with its own sound band.
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_stream(
        &mut self,
        user_id: Snowflake,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let strings = strings(cx);
        if self.timed_stream_user_id != Some(user_id) {
            self.cancel_stream_timers();
            self.timed_stream_user_id = Some(user_id);
        }
        let voice = self.voice.read(cx);
        let call_channel_id = voice.channel_id();
        let guild_id = voice.connected_place().map(|(guild_id, _)| guild_id);
        let is_paused = voice.is_video_paused(user_id);
        let is_deafened = voice.toggles().is_deafened();
        let state = self.session.read(cx).state();
        let voice_state = place_voice_states(state, voice)
            .into_iter()
            .find(|voice_state| voice_state.user_id == user_id);
        let picture = self.pictures.read(cx).picture(user_id).cloned();
        let status =
            watched_stream_status(voice_state.as_ref(), call_channel_id, picture.is_some());
        let person = self.person_of(user_id, guild_id, cx);
        let name = display_name(&person).to_owned();
        let is_undecodable = status != WatchedStreamStatus::Ended
            && !Voice::can_show_video_in(voice_state.as_ref().and_then(|state| state.video_codec));
        let is_waiting = !is_undecodable && status == WatchedStreamStatus::Connecting;
        self.follow_stream_timers(is_waiting, status == WatchedStreamStatus::Ended, cx);
        let sentence: Option<String> = match status {
            WatchedStreamStatus::Ended => Some(strings.screen_share().ended(&name)),
            _ if is_paused => Some(strings.screen_share().paused().to_owned()),
            _ if is_undecodable => Some(strings.desktop().screen_undecodable().to_owned()),
            _ if is_waiting && self.is_picture_late => Some(strings.screen_share().slow(&name)),
            _ if is_waiting => Some(strings.screen_share().connecting().to_owned()),
            _ => None,
        };
        // The drawn size, in physical pixels, for the layer and the decoder's scaling.
        let (width, height) = self.stage_size();
        if width > 0.0 && height > 0.0 {
            let scale = window.scale_factor();
            // Window sizes: a few thousand pixels at most.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let size = (
                (width * scale).round() as u32,
                (height * scale).round() as u32,
            );
            if self.shown_stream_size != Some(size) {
                self.shown_stream_size = Some(size);
                let voice = self.voice.clone();
                cx.defer(move |cx| {
                    voice.update(cx, |voice, cx| {
                        voice.set_stream_display_size(size.0, size.1, cx);
                    });
                });
            }
        }
        // shortcut: the watched stream's avatars (placeholder and header) stay still unless
        // "Always animate"; give them a hover area if the web's stream view gets one.
        let avatar_picture = person.avatar.map(|image| {
            profile_picture(image, COMPONENT_STREAM_VIEW_AVATAR_SIZE, false, window, cx)
        });
        let leading = Avatar::new(
            AvatarPerson::from_user(
                &person,
                person.avatar.map(|image| {
                    profile_picture(image, COMPONENT_CHAT_HEADER_ICON_SIZE, false, window, cx)
                }),
            ),
            COMPONENT_CHAT_HEADER_ICON_SIZE,
        )
        .into_any_element();
        let title: SharedString = strings.screen_share().screen_of(&name).into();
        let chip = (status != WatchedStreamStatus::Ended)
            .then(|| live_chip(strings.screen_share().live(), cx).into_any_element());
        let header = self.render_header(leading, title.clone(), chip, false, cx);
        let is_fullscreen = self.is_fullscreen;
        let shows_picture = picture.is_some() && !is_paused && status != WatchedStreamStatus::Ended;
        let picture_stage = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(color(tokens.component_stream_view_stage))
            .when(!is_fullscreen, |stage| {
                stage
                    .mx(length(COMPONENT_STREAM_VIEW_STAGE_INSET))
                    .rounded(length(COMPONENT_STREAM_VIEW_STAGE_RADIUS))
            })
            .child(self.stage_probe())
            .when_some(picture.filter(|_| shows_picture), |stage, picture| {
                stage.child(
                    video_view(&picture, VideoFit::Contain).when(!is_fullscreen, |picture| {
                        picture.rounded(length(COMPONENT_STREAM_VIEW_STAGE_RADIUS))
                    }),
                )
            })
            .when_some(sentence.clone(), |stage, sentence| {
                stage.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(length(SPACE_SM))
                        .p(length(SPACE_SM))
                        .child(Avatar::new(
                            AvatarPerson::from_user(&person, avatar_picture),
                            COMPONENT_STREAM_VIEW_AVATAR_SIZE,
                        ))
                        .child(
                            with_type(div(), TYPE_BODY)
                                .debug_selector(|| "stream-sentence".to_owned())
                                .text_center()
                                .text_color(color(tokens.component_stream_view_stage_text))
                                .child(sentence),
                        ),
                )
            });
        let sound_bar = (status != WatchedStreamStatus::Ended && !is_fullscreen)
            .then(|| self.render_stream_sound(user_id, is_deafened, cx));
        div()
            .id("stream-view")
            .debug_selector(|| "stream-view".to_owned())
            .role(Role::Region)
            .aria_label(title)
            .size_full()
            .flex()
            .flex_col()
            // No background of its own: the call view under it paints the same colour with the
            // sheet's corners, which a square fill here would cover (GPUI clips to a rectangle).
            .child(header)
            .child(picture_stage)
            .when(!is_fullscreen, |view| {
                view.child(
                    div()
                        .flex_none()
                        .h(length(COMPONENT_STREAM_VIEW_SOUND_BAR_HEIGHT))
                        .flex()
                        .items_center()
                        .gap(length(COMPONENT_STREAM_VIEW_SOUND_BAR_GAP))
                        .pl(length(COMPONENT_STREAM_VIEW_STAGE_INSET))
                        .pr(length(COMPONENT_CHAT_HEADER_PADDING_INLINE))
                        .children(sound_bar),
                )
            })
            // Exists from the start, so "connecting" then "stopped" are read out as they come.
            .child(polite_live_region(
                "stream-view-announcement",
                sentence.unwrap_or_default().into(),
            ))
            .into_any_element()
    }

    /// The screen's own sound, apart from the person's voice: mute and volume.
    fn render_stream_sound(
        &self,
        user_id: Snowflake,
        is_deafened: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let strings = strings(cx);
        let setting = Voice::stream_sound_setting(user_id, cx);
        let mute_voice = self.voice.downgrade();
        let volume_voice = self.voice.downgrade();
        let bounds = RangeBounds {
            minimum: f32::from(u16::try_from(MINIMUM_VOLUME_PERCENT).unwrap_or(0)),
            maximum: f32::from(u16::try_from(MAXIMUM_VOLUME_PERCENT).unwrap_or(200)),
            step: 1.0,
        };
        // Whole percents from 0 to 200: exact in `f32`.
        #[allow(clippy::cast_precision_loss)]
        let volume = setting.volume_percent as f32;
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(length(COMPONENT_STREAM_VIEW_SOUND_BAR_GAP))
            .child(
                IconButton::new(
                    "stream-mute",
                    if setting.is_locally_muted {
                        IconName::SpeakerX
                    } else {
                        IconName::SpeakerHigh
                    },
                    strings.screen_share().mute_stream(),
                )
                .sizes(
                    COMPONENT_CHAT_HEADER_BUTTON_SIZE,
                    COMPONENT_CHAT_HEADER_ICON_SIZE,
                )
                .toggled(setting.is_locally_muted)
                .on_click(move |_, cx| {
                    let _ =
                        mute_voice.update(cx, |voice, cx| voice.toggle_stream_muted(user_id, cx));
                }),
            )
            .child(
                div()
                    .w(length(COMPONENT_STREAM_VIEW_VOLUME_WIDTH))
                    .min_w_0()
                    .child(
                        RangeField::new(
                            "stream-volume",
                            strings.screen_share().stream_volume(),
                            volume,
                            bounds,
                            move |value| {
                                // Whole percents within 0 to 200.
                                #[allow(clippy::cast_possible_truncation)]
                                let percent = value.round() as i64;
                                strings.voice_settings().percent(percent).into()
                            },
                        )
                        .label_hidden()
                        .on_change(move |value, _, cx| {
                            // Snapped to whole percents within 0 to 200 by the slider.
                            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                            let percent = value.round().max(0.0) as u32;
                            let _ = volume_voice.update(cx, |voice, cx| {
                                voice.set_stream_volume(user_id, percent, cx);
                            });
                        }),
                    ),
            )
            .child(
                with_type(div(), TYPE_BODY_SM)
                    .flex_none()
                    .text_color(color(tokens.component_stream_view_sound_status_text))
                    .child(
                        strings
                            .voice_settings()
                            .percent(i64::from(setting.volume_percent)),
                    ),
            )
            .child(div().flex_1())
            .when(is_deafened, |bar| {
                bar.child(
                    with_type(div(), TYPE_BODY_SM)
                        .flex()
                        .items_center()
                        .gap(length(SPACE_2XS))
                        .text_color(color(tokens.component_stream_view_sound_status_text))
                        .child(icon(
                            IconName::Headphones,
                            COMPONENT_CALL_VIEW_LABEL_ICON_SIZE,
                            color(tokens.component_stream_view_sound_status_text),
                        ))
                        .child(strings.screen_share().deafened()),
                )
            })
            .into_any_element()
    }

    /// No picture after a while: say it is not coming. Ended: the sentence stays for a reading
    /// time, then the view goes; sharing again meanwhile cancels it.
    fn follow_stream_timers(&mut self, is_waiting: bool, is_ended: bool, cx: &mut Context<Self>) {
        if !is_waiting {
            self.late_timer = None;
            self.is_picture_late = false;
        } else if self.late_timer.is_none() && !self.is_picture_late {
            self.late_timer = Some(cx.spawn(async move |view, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(
                        COMPONENT_STREAM_VIEW_SLOW_CONNECT_DELAY.0,
                    ))
                    .await;
                let _ = view.update(cx, |view, cx| {
                    view.is_picture_late = true;
                    view.late_timer = None;
                    cx.notify();
                });
            }));
        }
        if !is_ended {
            self.ended_timer = None;
        } else if self.ended_timer.is_none() {
            self.ended_timer = Some(cx.spawn(async move |view, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(
                        COMPONENT_STREAM_VIEW_ENDED_CLOSE_DELAY.0,
                    ))
                    .await;
                let _ = view.update(cx, |view, cx| {
                    view.voice
                        .update(cx, |voice, cx| voice.watch_stream(None, cx));
                });
            }));
        }
    }
}

/// The "LIVE" chip beside someone who shares their screen.
pub(crate) fn live_chip(label: &'static str, cx: &App) -> impl IntoElement + use<> {
    let tokens = theme(cx);
    with_type(div(), TYPE_BADGE)
        .flex_none()
        .h(length(COMPONENT_LIVE_BADGE_HEIGHT))
        .px(length(COMPONENT_LIVE_BADGE_PADDING_INLINE))
        .rounded(length(COMPONENT_LIVE_BADGE_RADIUS))
        .bg(color(tokens.component_live_badge_background))
        .text_color(color(tokens.component_live_badge_text))
        .flex()
        .items_center()
        .child(label)
}

/// A dock key's colours: at rest, on (the apricot wash of "you, now"), off (a soft red), or
/// the red "Hang up".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyTone {
    Rest,
    On,
    Off,
    HangUp,
}

/// One key of the dock.
struct DockKey {
    id: &'static str,
    icon: IconName,
    /// Its accessible name.
    label: &'static str,
    /// Its tooltip: a toggle's next action.
    tooltip: &'static str,
    /// Words beside the icon, which make it a pill ("Hang up").
    words: Option<&'static str>,
    tone: KeyTone,
    is_pressed: Option<bool>,
}

/// A round key on its lip (or a pill, with words); pressed, it sinks onto the lip.
#[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
fn dock_key(
    key: &DockKey,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let tokens = theme(cx);
    let (fill, fill_hover, ink, ink_hover, lip_colour) = match key.tone {
        KeyTone::Rest => (
            tokens.component_call_view_control_background,
            tokens.component_call_view_control_background_hover,
            tokens.component_call_view_control_text,
            tokens.component_call_view_control_text_hover,
            tokens.component_call_view_control_lip,
        ),
        KeyTone::On => (
            tokens.component_call_view_control_background_active,
            tokens.component_call_view_control_background_active_hover,
            tokens.component_call_view_control_text_active,
            tokens.component_call_view_control_text_active_hover,
            tokens.component_call_view_control_lip,
        ),
        KeyTone::Off => (
            tokens.component_call_view_control_off_background,
            tokens.component_call_view_control_off_background_hover,
            tokens.component_call_view_control_off_text,
            tokens.component_call_view_control_off_text,
            tokens.component_call_view_control_off_lip,
        ),
        KeyTone::HangUp => (
            tokens.component_call_view_hang_up_background,
            tokens.component_call_view_hang_up_background_hover,
            tokens.component_call_view_hang_up_text,
            tokens.component_call_view_hang_up_text,
            tokens.component_call_view_hang_up_lip,
        ),
    };
    let key_id = key.id;
    let id = ElementId::from(key_id);
    let focus_handle = remembered_focus_handle(&id, window, cx);
    let hover = remembered_hover(&id, window, cx);
    let is_hovered = *hover.read(cx);
    let is_ring_shown = is_focus_visible(&focus_handle, window);
    let ink = color(if is_hovered { ink_hover } else { ink });
    let sink = if cx.reduce_motion() {
        0.0
    } else {
        COMPONENT_CALL_VIEW_CONTROL_LIP_HEIGHT - COMPONENT_CALL_VIEW_CONTROL_LIP_HEIGHT_PRESSED
    };
    let tooltip = SharedString::from(key.tooltip);
    div()
        .id(id)
        .debug_selector(move || key_id.to_owned())
        .role(Role::Button)
        .aria_label(SharedString::from(key.label))
        .when_some(key.is_pressed, |button, is_on| {
            button.aria_toggled(if is_on { Toggled::True } else { Toggled::False })
        })
        .track_focus(&focus_handle)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(length(COMPONENT_CALL_VIEW_CONTROL_SIZE))
        .map(|button| match key.words {
            Some(_) => button
                .pl(length(COMPONENT_CALL_VIEW_HANG_UP_PADDING_START))
                .pr(length(COMPONENT_CALL_VIEW_HANG_UP_PADDING_END))
                .gap(length(COMPONENT_CALL_VIEW_HANG_UP_GAP)),
            None => button.w(length(COMPONENT_CALL_VIEW_CONTROL_SIZE)),
        })
        .rounded_full()
        .bg(color(if is_hovered { fill_hover } else { fill }))
        .text_color(ink)
        .shadow(lip(
            color(lip_colour),
            COMPONENT_CALL_VIEW_CONTROL_LIP_HEIGHT,
        ))
        .active(move |style| style.top(px(sink)))
        .cursor_pointer()
        .tooltip(move |_, cx| crate::components::Tooltip::view(tooltip.clone(), cx))
        .tooltip_show_delay(crate::components::Tooltip::show_delay())
        .on_hover(move |is_hovered, _, cx| {
            hover.update(cx, |remembered, cx| {
                if *remembered != *is_hovered {
                    *remembered = *is_hovered;
                    cx.notify();
                }
            });
        })
        .on_click(move |_, window, cx| {
            play_interface_sound(InterfaceSound::Press, cx);
            on_click(window, cx);
        })
        .child(icon(key.icon, COMPONENT_CALL_VIEW_CONTROL_ICON_SIZE, ink))
        .when_some(key.words, |button, words| {
            button.child(
                with_type(div(), TYPE_BUTTON)
                    .whitespace_nowrap()
                    .child(words),
            )
        })
        .when(is_ring_shown, |button| {
            button.child(focus_ring(COMPONENT_CALL_VIEW_CONTROL_SIZE / 2.0, cx))
        })
        .into_any_element()
}

impl super::DuskShell {
    /// Shows the call view while the call view is open or a screen is watched, focused, and
    /// gives focus back to what had it when it closes.
    pub(super) fn follow_call_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(voice) = self.voice.clone() else {
            return;
        };
        let is_wanted = {
            let voice = voice.read(cx);
            voice.is_call_view_open() || voice.watched_stream_user_id().is_some()
        };
        match (is_wanted, self.call_view.is_some()) {
            (true, false) => {
                let session = self.session.clone();
                let view = cx.new(|cx| CallView::new(session, voice, cx));
                // Lives as long as the view, which goes with the call view.
                cx.subscribe_in(&view, window, |shell, _, event, window, cx| match event {
                    CallViewEvent::PressScreenShare => shell.press_screen_share(window, cx),
                    CallViewEvent::Invite => shell.invite_from_call(window, cx),
                    CallViewEvent::OpenVoiceSettings => {
                        shell.open_user_settings_on(Some(UserSettingsSection::Voice), window, cx);
                    }
                    CallViewEvent::OpenPerson { user, position } => {
                        let name = SharedString::from(display_name(user).to_owned());
                        shell.open_voice_person_popover(
                            user.id,
                            name,
                            Some(user.clone()),
                            *position,
                            window,
                            cx,
                        );
                    }
                })
                .detach();
                let opener = window.focused(cx);
                let focus = view.read(cx).focus.clone();
                focus.focus(window, cx);
                self.call_view = Some((view, opener));
            }
            (false, true) => {
                if let Some((view, opener)) = self.call_view.take() {
                    if view.read(cx).has_made_window_fullscreen() && window.is_fullscreen() {
                        window.toggle_fullscreen();
                    }
                    let focus = opener.unwrap_or_else(|| self.root_focus.clone());
                    focus.focus(window, cx);
                }
            }
            _ => {}
        }
        let is_covered = self.call_view.is_some();
        self.conversation.update(cx, |conversation, cx| {
            conversation.set_covered_by_call_view(is_covered, cx);
        });
    }

    /// "Invite someone" in a call nobody else is in: the server's invite dialog in a voice
    /// channel, the group's "Add friends" in a group's call.
    fn invite_from_call(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(voice) = self.voice.clone() else {
            return;
        };
        let (place, conversation_id) = {
            let voice = voice.read(cx);
            (voice.connected_place(), voice.call_conversation_id())
        };
        if let Some((guild_id, _)) = place {
            self.open_invite_people(guild_id, window, cx);
        } else if let Some(conversation_id) = conversation_id {
            self.home.update(cx, |home, cx| {
                home.open_people_picker(Some(conversation_id), window, cx);
            });
        }
    }

    /// The call view in the sheet's place, unless it fills the window.
    pub(super) fn sheet_call_view(&self, cx: &App) -> Option<Entity<CallView>> {
        self.call_view
            .as_ref()
            .map(|(view, _)| view.clone())
            .filter(|view| !view.read(cx).is_fullscreen())
    }

    /// The call view over the whole window, in full screen.
    pub(super) fn render_fullscreen_call_view(&self, cx: &App) -> Option<AnyElement> {
        let (view, _) = self.call_view.as_ref()?;
        view.read(cx).is_fullscreen().then(|| {
            div()
                .absolute()
                .inset_0()
                .child(view.clone())
                .into_any_element()
        })
    }
}

#[cfg(test)]
#[path = "call_view_tests.rs"]
mod tests;
