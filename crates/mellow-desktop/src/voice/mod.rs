//! Voice channels on the desktop (`voice-session.svelte.ts`, `voice.ts`, `voice-toggles.ts`,
//! ADR-0030, ADR-0051): one [`Voice`] entity for the app, kept as a GPUI global, joins and leaves
//! channels with `mellow_media::VoiceSession` (str0m), keeps the microphone and headset toggles,
//! the voice settings and each person's volume in the preferences, plays the cues and announces
//! who joins and leaves.
//!
//! Threads: the engine runs on its own threads; starting it (resolving the instance's address,
//! opening the devices) runs on the network runtime's blocking pool, and stopping it (joining its
//! threads) on a short-lived thread, never on the UI thread. Its events reach the UI a burst at a
//! time with one `notify` (a few per second at most: phases, the round trip every 2 s and
//! speaking edges, never audio frames). The engine's own event channel is unbounded: a stalled UI
//! only stops the forwarding thread, so later event sources must stay this rare.
//!
//! Only one start runs at a time: joining another channel while it runs retargets it, and leaving
//! keeps it aside so a join soon after reuses it. A second start could otherwise send a stale
//! `voice_leave` (it names no channel) that ends the newer call.
//!
//! How later work plugs in:
//! - **Voice settings section** (`settings/user/voice.rs`): reads `preferences(cx).voice_settings`
//!   and changes it only through [`change_voice_settings`]; the entity notices and applies the
//!   difference to a live call (devices, input mode and key, processing, volumes), to the
//!   microphone test and to the sounds outside it. The devices are listed with
//!   [`Voice::audio_devices`] off the UI thread (tests inject synthetic ones). The meter reads
//!   [`Voice::microphone_decibels`]: the call's microphone, else the test's, which only a click
//!   starts. The push-to-talk key is a W3C code (`shared_logic::push_to_talk_keys`).
//! - **Global push-to-talk** ([`global_push_to_talk`]): the listener calls
//!   [`Voice::global_push_to_talk_key_changed`], next to the in-window handler
//!   ([`Voice::push_to_talk_key_down`] and friends); pressing and releasing are idempotent, so a
//!   key heard by both while the window is focused presses once.
//! - **Soundboard** (`soundboard.rs`): [`Voice::play_soundboard_sound`] sends the reader's
//!   sounds, [`Voice::soundboard_block`] says why it cannot; played sounds, join sounds and
//!   previews play here.
//! - **Camera** (`camera.rs`): [`Voice::toggle_camera`] for the panel, the settings' preview,
//!   and the chosen camera (`VoiceSettings::camera_device_id`) applied live.

mod camera;
pub mod global_push_to_talk;
pub mod media_settings;
pub mod screen_share;
mod soundboard;
mod video;
pub mod video_view;

pub use self::video::ShownPicture;

pub use camera::{
    CameraBlock, CameraPhase, CameraProblem, CamerasFactory, open_camera_settings_label,
    open_camera_system_settings, system_cameras,
};

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, Context, Entity, Global, Modifiers, SharedString, Subscription, Task,
};
use mellow_client_core::GatewayHandle;
use mellow_client_core::shared_logic::push_to_talk_keys::{
    ModifierKey, PushToTalkKeyEffect, code_of_modifier, code_of_toolkit_key, push_to_talk_key_down,
    push_to_talk_key_up,
};
use mellow_client_core::shared_logic::voice_panel::{
    ParticipantChange, VoiceProblem, participant_change,
};
use mellow_client_core::shared_logic::voice_settings::{
    MAXIMUM_VOLUME_PERCENT, PersonVoiceSetting, StoredVoiceToggles, VoiceInputMode, VoiceSettings,
    is_character_key, is_remembered_device_present,
};
use mellow_client_core::state::StateChange;
use mellow_media::{
    AudioDeviceDescription, AudioDeviceError, AudioDevices, AudioDirection, ConnectionProblem,
    InMemoryPersonVoiceSettings, LocalSound, MicrophoneTest, MicrophoneTestOptions,
    PersonSoundSource, PersonVoiceSettingsStore as _, SoundCache, SoundPlayer,
    SoundboardSoundsToStop, SystemAudioDevices, VoiceCue, VoicePhase, VoiceSession,
    VoiceSessionEvent, VoiceSessionOptions, VoiceToggles,
};
use mellow_protocol::{ClientFrame, Snowflake};

use crate::preferences::{PreferencesStore, change_preferences, preferences};
use crate::session::{Session, StateChanged, VoiceSignal};
use crate::tokio_bridge::spawn_on_network_runtime;

use self::global_push_to_talk::GlobalPushToTalkStatus;
use self::media_settings::{gain_of_percent, input_mode_of, person_setting_of, processing_of};

/// The push-to-talk key as the global listener of the current binding reports it.
#[derive(Debug, Clone, Copy, Default)]
struct GlobalPushToTalkKey {
    /// Heard going down and not yet up.
    is_held: bool,
    /// The binding delivered a release: until it has, losing focus releases the key anyway, so a
    /// listener that never reports one cannot leave the microphone open.
    has_reported_release: bool,
}

/// Bounds the forwarding queue to the UI; when it is full the forwarding thread waits (the
/// engine's own channel behind it is unbounded).
const VOICE_EVENT_QUEUE_CAPACITY: usize = 64;

/// Opens the audio devices; tests hand synthetic ones.
pub type AudioDevicesFactory = Arc<dyn Fn() -> Box<dyn AudioDevices> + Send + Sync>;

/// Where a call stands, as the panel says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallPhase {
    /// Until media flows in this channel for the first time.
    Connecting,
    Connected,
    /// Media flowed, then stopped: offering again in silence.
    Reconnecting,
}

/// The joined channel, or conversation (a private call, ADR-0062).
struct Call {
    channel_id: Snowflake,
    /// `None` in a conversation's call.
    guild_id: Option<Snowflake>,
    phase: CallPhase,
    /// When media first flowed in this channel, on the monotonic clock: the call's length
    /// counts from here.
    joined_at: Option<Instant>,
    round_trip: Option<Duration>,
    is_self_speaking: bool,
    devices: DeviceNotices,
    /// The attempt whose start brings this call's engine.
    start_attempt: u64,
    /// The settings the engine was started with: what changed during the start is applied once
    /// it is claimed.
    start_settings: VoiceSettings,
    /// Shared with the engine: a person's volume set during the start reaches it.
    person_settings: Arc<InMemoryPersonVoiceSettings>,
    /// `None` while it starts.
    engine: Option<VoiceSession>,
    /// The Opus bitrate last given to the engine (ADR-0066); `None` until it is claimed.
    applied_bitrate: Option<u32>,
    /// Brings the engine's events here; dropped with the call.
    event_pump: Option<Task<()>>,
}

// Independent flags of separate features (stored toggles read, push-to-talk held, hearing
// yourself, the key recorder): no state machine hides here.
#[allow(clippy::struct_excessive_bools)]
pub struct Voice {
    session: Entity<Session>,
    devices: AudioDevicesFactory,
    toggles: VoiceToggles,
    /// The stored toggles are read once, when the preferences are.
    has_read_stored_toggles: bool,
    call: Option<Call>,
    /// A call left while its engine was still starting: a join reuses the start, else the engine
    /// is stopped when it arrives.
    abandoned_start: Option<Call>,
    problem: Option<VoiceProblem>,
    /// Who joined or left the call last, read out politely.
    announcement: SharedString,
    is_push_to_talk_pressed: bool,
    global_push_to_talk_key: GlobalPushToTalkKey,
    global_push_to_talk_status: GlobalPushToTalkStatus,
    /// Modifier keys held at the last change, to tell a press from a release.
    held_modifiers: Modifiers,
    /// The settings last applied to the engine and the sounds.
    applied_settings: VoiceSettings,
    /// Sounds outside a call: the leave cue, toggles, the chime. Started at the first one.
    sound_player: Option<SoundPlayer>,
    /// Soundboard sounds already downloaded, decoded.
    sound_cache: SoundCache,
    /// The settings' microphone test, outside a call only.
    microphone_test: Option<MicrophoneTest>,
    /// "Hear yourself", in the test or in the call.
    is_monitoring: bool,
    /// The settings' key recorder has focus: the keys it hears are not push-to-talk.
    is_recording_push_to_talk_key: bool,
    /// Bumped by each join: a start that finishes after a leave or another join is stopped.
    attempt: u64,
    camera: camera::CameraState,
    /// Others' cameras and screens: the call view, the watched screen, their pictures.
    video: video::CallVideo,
    /// Your own shared screen.
    screen: screen_share::ScreenSharing,
    /// Who was in the conversation's call at the last change, to tell who joins and leaves.
    call_participant_ids: Vec<Snowflake>,
    /// People muted by default in this call (blocked) whom the reader turned up for it.
    turned_up_user_ids: HashSet<Snowflake>,
    /// People the default mute covers now, so it is lifted when it no longer applies.
    default_muted_user_ids: HashSet<Snowflake>,
    #[cfg(test)]
    call_sound_counts: CallSoundCounts,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for Voice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Voice")
            .field("toggles", &self.toggles)
            .field("channel_id", &self.channel_id())
            .field("phase", &self.phase())
            .field("problem", &self.problem)
            .finish_non_exhaustive()
    }
}

/// Everyone's voice and shared-screen sound settings kept in the preferences, for a new call.
fn person_settings_from_preferences(cx: &App) -> Arc<InMemoryPersonVoiceSettings> {
    let store = Arc::new(InMemoryPersonVoiceSettings::default());
    if let Some(preferences) = preferences(cx) {
        for (user_id, setting) in &preferences.voice_people {
            store.write_person_setting(
                PersonSoundSource::Voice,
                *user_id,
                person_setting_of(*setting),
            );
        }
    }
    video::seed_stream_sound_settings(&store, cx);
    store
}

/// Looped call sounds handed to the sound player and stopped there, counted in tests.
#[cfg(test)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CallSoundCounts {
    pub started: u32,
    pub stopped: u32,
}

/// The user's own entry left the call's participants while they were in it: the instance
/// dropped them, which the engine treats as a lost voice state (it offers again after a grace).
fn is_own_call_entry_dropped(before: &[Snowflake], now: &[Snowflake], own: Snowflake) -> bool {
    before.contains(&own) && !now.contains(&own)
}

/// The app's voice, as a global.
struct VoiceGlobal(Entity<Voice>);

impl Global for VoiceGlobal {}

/// Creates the app's voice, following `session`.
pub fn install_voice(
    session: &Entity<Session>,
    devices: AudioDevicesFactory,
    cx: &mut App,
) -> Entity<Voice> {
    let voice = cx.new(|cx| Voice::new(session.clone(), devices, cx));
    cx.set_global(VoiceGlobal(voice.clone()));
    voice
}

/// The system's devices.
#[must_use]
pub fn system_audio_devices() -> AudioDevicesFactory {
    Arc::new(|| Box::new(SystemAudioDevices))
}

/// The app's voice; `None` before [`install_voice`] (tests of other views).
#[must_use]
pub fn voice(cx: &App) -> Option<Entity<Voice>> {
    cx.try_global::<VoiceGlobal>()
        .map(|global| global.0.clone())
}

/// Changes the voice settings and saves them; a live call follows.
pub fn change_voice_settings(cx: &mut App, change: impl FnOnce(&mut VoiceSettings) + 'static) {
    change_preferences(cx, move |preferences| {
        change(&mut preferences.voice_settings);
    });
}

/// How long quitting waits for the gateway to take `voice_leave`: the server would otherwise keep
/// the person in the channel until its media timeout. A local socket takes it at once; this only
/// bounds a stalled connection.
const LEAVE_ON_QUIT_TIMEOUT: Duration = Duration::from_millis(500);
/// How often the quit looks at the gateway's queue while it waits.
const LEAVE_ON_QUIT_POLL_INTERVAL: Duration = Duration::from_millis(5);

/// Leaves the call when the app quits, however it quits (the menu, the tray, Cmd+Q, the Dock, a
/// logout): `voice_leave` goes out before the session ends the connection. Registered before
/// `Session::end_connection_when_the_app_quits`, since quit handlers run in that order.
pub fn leave_the_call_when_the_app_quits(cx: &mut App) {
    cx.on_app_quit(|cx| {
        let gateway = voice(cx).and_then(|voice| voice.update(cx, Voice::leave_before_quitting));
        if let Some(gateway) = gateway {
            let taken = spawn_on_network_runtime(cx, async move {
                while !gateway.has_no_frame_waiting() {
                    tokio::time::sleep(LEAVE_ON_QUIT_POLL_INTERVAL).await;
                }
            });
            if cx
                .foreground_executor()
                .block_with_timeout(LEAVE_ON_QUIT_TIMEOUT, taken)
                .is_err()
            {
                tracing::warn!("could not leave the call before exiting");
            }
        }
        std::future::ready(())
    })
    .detach();
}

/// The message chime: through the call when there is one (the echo canceller hears it), else
/// on the chosen output.
pub fn play_notification_chime(cx: &mut App) {
    // No app voice: a test of another view, which plays nothing.
    if let Some(voice) = voice(cx) {
        voice.update(cx, |voice, _| voice.play_notification_chime());
    }
}

fn stored_toggles(toggles: VoiceToggles) -> StoredVoiceToggles {
    StoredVoiceToggles {
        is_microphone_muted: toggles.is_muted(),
        is_deafened: toggles.is_deafened(),
        was_microphone_muted_before_deafening: toggles.was_muted_before_deafening(),
    }
}

pub(crate) fn current_settings(cx: &App) -> VoiceSettings {
    preferences(cx).map_or(VoiceSettings::DEFAULT, |preferences| {
        preferences.voice_settings.clone()
    })
}

/// The instance's IPv4 address (its media socket listens on IPv4 only).
async fn instance_ipv4_address(host: String) -> Option<Ipv4Addr> {
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    if let Ok(address) = host.parse::<IpAddr>() {
        return match address {
            IpAddr::V4(address) => Some(address),
            IpAddr::V6(_) => None,
        };
    }
    tokio::net::lookup_host((host.as_str(), 0))
        .await
        .ok()?
        .find_map(|address| match address.ip() {
            IpAddr::V4(address) => Some(address),
            IpAddr::V6(_) => None,
        })
}

/// What starting the engine found.
struct StartedEngine {
    engine: VoiceSession,
    events: std::sync::mpsc::Receiver<VoiceSessionEvent>,
    is_input_device_missing: bool,
    is_output_device_missing: bool,
}

/// What starting an engine needs.
struct EngineStart {
    host: String,
    channel_id: Snowflake,
    own_user_id: Snowflake,
    settings: VoiceSettings,
    toggles: VoiceToggles,
    devices: Box<dyn AudioDevices>,
    gateway: GatewayHandle,
    store: Arc<InMemoryPersonVoiceSettings>,
}

/// Resolves the instance, lists the devices (to tell a chosen one unplugged) and starts the
/// engine, on the network runtime; opening devices blocks, so it runs on the blocking pool.
async fn start_engine(start: EngineStart) -> Option<StartedEngine> {
    let EngineStart {
        host,
        channel_id,
        own_user_id,
        settings,
        toggles,
        devices,
        gateway,
        store,
    } = start;
    let Some(server_address) = instance_ipv4_address(host).await else {
        tracing::warn!("the instance has no IPv4 address for voice");
        return None;
    };
    let mut options = VoiceSessionOptions::new(channel_id, own_user_id, server_address);
    options.toggles = toggles;
    options.input_mode = input_mode_of(&settings);
    options.processing = processing_of(&settings);
    options.output_volume = gain_of_percent(settings.output_volume_percent);
    options.soundboard_volume = gain_of_percent(settings.soundboard_volume_percent);
    options
        .input_device_id
        .clone_from(&settings.input_device_id);
    options
        .output_device_id
        .clone_from(&settings.output_device_id);
    let started = tokio::task::spawn_blocking(move || {
        let device_ids = |listed: Result<Vec<AudioDeviceDescription>, AudioDeviceError>| {
            listed.ok().map(|devices| {
                devices
                    .into_iter()
                    .map(|device| device.id)
                    .collect::<Vec<_>>()
            })
        };
        let inputs = device_ids(devices.input_devices());
        let outputs = device_ids(devices.output_devices());
        let signalling = Box::new(move |frame| gateway.send(frame));
        VoiceSession::join(options, devices, signalling, store).map(|(engine, events)| {
            StartedEngine {
                engine,
                events,
                is_input_device_missing: !is_remembered_device_present(
                    inputs.as_deref(),
                    settings.input_device_id.as_deref(),
                ),
                is_output_device_missing: !is_remembered_device_present(
                    outputs.as_deref(),
                    settings.output_device_id.as_deref(),
                ),
            }
        })
    })
    .await;
    match started {
        Ok(Ok(started)) => Some(started),
        Ok(Err(error)) => {
            tracing::warn!(%error, "voice could not start");
            None
        }
        Err(error) => {
            tracing::warn!(%error, "voice's start was cut short");
            None
        }
    }
}

/// Stops an engine off the UI thread: dropping it joins its threads. `should_tell_the_server`
/// sends `voice_leave` first.
fn stop_engine(engine: VoiceSession, should_tell_the_server: bool) {
    let stop = move || {
        if should_tell_the_server {
            engine.leave();
        } else {
            drop(engine);
        }
    };
    if let Err(error) = std::thread::Builder::new()
        .name("mellow-voice-stop".into())
        .spawn(stop)
    {
        // The engine was moved into the closure that failed to start, and dropped with it.
        tracing::warn!(error = %error.kind(), "cannot start the thread stopping voice");
    }
}

impl Voice {
    fn new(session: Entity<Session>, devices: AudioDevicesFactory, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![
            cx.subscribe(&session, |voice, _, signal: &VoiceSignal, cx| {
                voice.follow_gateway(signal, cx);
            }),
            cx.subscribe(&session, |voice, _, changes: &StateChanged, cx| {
                voice.follow_state(&changes.0, cx);
            }),
            cx.observe_global::<PreferencesStore>(Self::follow_preferences),
        ];
        let mut voice = Self {
            session,
            devices,
            toggles: VoiceToggles::default(),
            has_read_stored_toggles: false,
            call: None,
            abandoned_start: None,
            problem: None,
            announcement: SharedString::default(),
            is_push_to_talk_pressed: false,
            global_push_to_talk_key: GlobalPushToTalkKey::default(),
            global_push_to_talk_status: GlobalPushToTalkStatus::Off,
            held_modifiers: Modifiers::default(),
            applied_settings: VoiceSettings::DEFAULT,
            sound_player: None,
            sound_cache: SoundCache::default(),
            microphone_test: None,
            is_monitoring: false,
            is_recording_push_to_talk_key: false,
            attempt: 0,
            camera: camera::CameraState::new(system_cameras()),
            video: video::CallVideo::new(cx),
            screen: screen_share::ScreenSharing::system(),
            call_participant_ids: Vec::new(),
            turned_up_user_ids: HashSet::new(),
            default_muted_user_ids: HashSet::new(),
            #[cfg(test)]
            call_sound_counts: CallSoundCounts::default(),
            _subscriptions: subscriptions,
        };
        voice.screen.learn_the_picker_in_the_background(cx);
        voice.follow_preferences(cx);
        voice
    }

    // ---- What the interface reads ----

    /// The joined channel, also while connecting.
    #[must_use]
    pub fn channel_id(&self) -> Option<Snowflake> {
        self.call.as_ref().map(|call| call.channel_id)
    }

    /// The joined server channel and its server; `None` in a conversation's call.
    #[must_use]
    pub fn connected_place(&self) -> Option<(Snowflake, Snowflake)> {
        let call = self.call.as_ref()?;
        call.guild_id.map(|guild_id| (guild_id, call.channel_id))
    }

    /// When media first flowed in the joined channel; `None` until then.
    #[must_use]
    pub fn joined_at(&self) -> Option<Instant> {
        self.call.as_ref().and_then(|call| call.joined_at)
    }

    /// The conversation whose call this is (ADR-0062), also while connecting.
    #[must_use]
    pub fn call_conversation_id(&self) -> Option<Snowflake> {
        self.call
            .as_ref()
            .filter(|call| call.guild_id.is_none())
            .map(|call| call.channel_id)
    }

    #[must_use]
    pub fn phase(&self) -> Option<CallPhase> {
        self.call.as_ref().map(|call| call.phase)
    }

    /// The round trip to the instance, once measured.
    #[must_use]
    pub fn round_trip(&self) -> Option<Duration> {
        self.call.as_ref().and_then(|call| call.round_trip)
    }

    /// The user's own speaking ring (the server never reports a user to themselves).
    #[must_use]
    pub fn is_self_speaking(&self) -> bool {
        self.call.as_ref().is_some_and(|call| call.is_self_speaking)
    }

    #[must_use]
    pub fn toggles(&self) -> VoiceToggles {
        self.toggles
    }

    #[must_use]
    pub fn problem(&self) -> Option<VoiceProblem> {
        self.problem
    }

    /// Who joined or left the call last.
    #[must_use]
    pub fn announcement(&self) -> SharedString {
        self.announcement.clone()
    }

    /// What the panel says about devices: a chosen one unplugged, or none at all.
    #[must_use]
    pub fn device_notices(&self) -> DeviceNotices {
        self.call
            .as_ref()
            .map_or_else(DeviceNotices::default, |call| call.devices)
    }

    /// Whether the push-to-talk key also works while another app is focused.
    #[must_use]
    pub fn global_push_to_talk_status(&self) -> &GlobalPushToTalkStatus {
        &self.global_push_to_talk_status
    }

    fn set_global_push_to_talk_status(
        &mut self,
        status: GlobalPushToTalkStatus,
        cx: &mut Context<Self>,
    ) {
        if self.global_push_to_talk_status != status {
            self.global_push_to_talk_status = status;
            cx.notify();
        }
    }

    /// The live engine, once started: the soundboard plays through it.
    #[must_use]
    pub fn engine(&self) -> Option<&VoiceSession> {
        self.call.as_ref().and_then(|call| call.engine.as_ref())
    }

    /// The devices, to list them off the UI thread (enumerating blocks).
    #[must_use]
    pub fn audio_devices(&self) -> Box<dyn AudioDevices> {
        (self.devices)()
    }

    /// Connected with a working microphone: the settings' meter reads it rather than a test.
    #[must_use]
    pub fn is_microphone_live(&self) -> bool {
        self.call
            .as_ref()
            .is_some_and(|call| call.engine.is_some() && !call.devices.is_microphone_unavailable)
    }

    /// The level the settings' meter shows, in dBFS after the input volume; `None` while nothing
    /// listens. An atomic read: cheap enough for every redraw of the meter.
    #[must_use]
    pub fn microphone_decibels(&self) -> Option<f32> {
        match (self.microphone_test.as_ref(), self.engine()) {
            (Some(test), _) => test.decibels(),
            (None, Some(engine)) if self.is_microphone_live() => engine.microphone_decibels(),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_microphone_test_running(&self) -> bool {
        self.microphone_test.is_some()
    }

    /// The test found no microphone to open.
    #[must_use]
    pub fn has_microphone_test_failed(&self) -> bool {
        self.microphone_test
            .as_ref()
            .is_some_and(MicrophoneTest::is_microphone_unavailable)
    }

    #[must_use]
    pub fn is_monitoring(&self) -> bool {
        self.is_monitoring
    }

    /// The volume and local mute the reader gave `user_id`.
    #[must_use]
    pub fn person_setting(user_id: Snowflake, cx: &App) -> PersonVoiceSetting {
        preferences(cx).map_or_else(PersonVoiceSetting::default, |preferences| {
            preferences.voice_person(user_id)
        })
    }

    /// The setting stored for `user_id`, if the reader chose one.
    fn stored_person_setting(user_id: Snowflake, cx: &App) -> Option<PersonVoiceSetting> {
        preferences(cx).and_then(|preferences| {
            preferences
                .voice_people
                .iter()
                .find(|(id, _)| *id == user_id)
                .map(|(_, setting)| *setting)
        })
    }

    /// Whether `user_id` is off for the reader by default now: someone they blocked, in the
    /// conversation's call they are in, not turned up during it (ADR-0062).
    fn is_muted_by_default_now(&self, user_id: Snowflake, cx: &App) -> bool {
        self.call_conversation_id().is_some()
            && !self.turned_up_user_ids.contains(&user_id)
            && self
                .session
                .read(cx)
                .state()
                .is_muted_by_default_in_calls(user_id)
    }

    /// The volume and local mute `user_id` is heard with now: the stored choice (or the default),
    /// turned off while they are muted by default in a call. The default mute is never stored.
    #[must_use]
    pub fn effective_person_setting(&self, user_id: Snowflake, cx: &App) -> PersonVoiceSetting {
        let base = Self::stored_person_setting(user_id, cx).unwrap_or_default();
        if self.is_muted_by_default_now(user_id, cx) {
            PersonVoiceSetting {
                is_locally_muted: true,
                ..base
            }
        } else {
            base
        }
    }

    /// Hands the engine (or the store a starting engine reads) the effective setting of everyone
    /// the default mute may concern: the people the user blocked, and those it covered before.
    /// Run after each join or move, and after each relationship change.
    fn apply_default_mutes(&mut self, cx: &App) {
        let blocked: Vec<Snowflake> = self
            .session
            .read(cx)
            .state()
            .relationships_of_kind(mellow_protocol::RelationshipKind::Blocked)
            .iter()
            .map(|relationship| relationship.user.id)
            .collect();
        let concerned: HashSet<Snowflake> = blocked
            .into_iter()
            .chain(self.default_muted_user_ids.iter().copied())
            .collect();
        let mut now_muted = HashSet::new();
        for user_id in concerned {
            let setting = self.effective_person_setting(user_id, cx);
            if self.is_muted_by_default_now(user_id, cx) {
                now_muted.insert(user_id);
            }
            self.push_person_setting(user_id, setting);
        }
        self.default_muted_user_ids = now_muted;
    }

    /// The engine hears `user_id` with `setting`; a starting engine reads it from its store.
    fn push_person_setting(&self, user_id: Snowflake, setting: PersonVoiceSetting) {
        let Some(call) = self.call.as_ref() else {
            return;
        };
        match call.engine.as_ref() {
            Some(engine) => engine.set_person_setting(
                PersonSoundSource::Voice,
                user_id,
                person_setting_of(setting),
            ),
            None => call.person_settings.write_person_setting(
                PersonSoundSource::Voice,
                user_id,
                person_setting_of(setting).clamped(),
            ),
        }
    }

    // ---- Joining and leaving ----

    // ---- The settings' microphone test ----

    /// Opens the microphone for the settings' meter, from a click; outside a call only.
    pub fn start_microphone_test(&mut self, cx: &mut Context<Self>) {
        if self.microphone_test.is_some() || self.is_microphone_live() {
            return;
        }
        let settings = current_settings(cx);
        let options = MicrophoneTestOptions {
            processing: processing_of(&settings),
            input_device_id: settings.input_device_id,
            output_device_id: settings.output_device_id,
            is_monitoring: self.is_monitoring,
        };
        match MicrophoneTest::start((self.devices)(), options) {
            Ok(test) => self.microphone_test = Some(test),
            Err(error) => {
                tracing::warn!(error = %error.kind(), "cannot start the microphone test");
            }
        }
        cx.notify();
    }

    /// Leaving the settings' page stops the test, frees the microphone and stops hearing
    /// yourself.
    pub fn stop_microphone_test(&mut self, cx: &mut Context<Self>) {
        self.microphone_test = None;
        self.set_monitoring(false, cx);
    }

    /// "Hear yourself": what others would hear plays on your output. Outside a call it starts the
    /// microphone test, since this is a click.
    pub fn set_monitoring(&mut self, is_on: bool, cx: &mut Context<Self>) {
        self.is_monitoring = is_on;
        if is_on && self.microphone_test.is_none() && !self.is_microphone_live() {
            self.start_microphone_test(cx);
        }
        if let Some(test) = self.microphone_test.as_ref() {
            test.set_monitoring(is_on);
        }
        if let Some(engine) = self.engine() {
            engine.set_monitoring(is_on);
        }
        cx.notify();
    }

    /// The settings' key recorder took or lost focus.
    pub fn set_recording_push_to_talk_key(&mut self, is_recording: bool) {
        self.is_recording_push_to_talk_key = is_recording;
    }

    #[must_use]
    pub fn is_recording_push_to_talk_key(&self) -> bool {
        self.is_recording_push_to_talk_key
    }

    /// Joins `channel_id` (a click on its row). Joining another channel while in one moves
    /// there with the same microphone, as the web does.
    pub fn join(&mut self, channel_id: Snowflake, cx: &mut Context<Self>) {
        let state = self.session.read(cx).state();
        let Some(guild_id) = state.guild_of_channel(channel_id).map(|guild| guild.id) else {
            return;
        };
        let is_voice_enabled = state.is_voice_enabled();
        self.join_place(channel_id, Some(guild_id), is_voice_enabled, cx);
    }

    /// Joins the call of the conversation `conversation_id` (ADR-0062): answering is joining.
    /// Like a channel, it moves the voice there from a channel or another call.
    pub fn join_call(&mut self, conversation_id: Snowflake, cx: &mut Context<Self>) {
        let state = self.session.read(cx).state();
        if state.direct_message_channel(conversation_id).is_none() {
            return;
        }
        let is_calls_enabled = state.is_calls_enabled();
        self.join_place(conversation_id, None, is_calls_enabled, cx);
    }

    fn join_place(
        &mut self,
        channel_id: Snowflake,
        guild_id: Option<Snowflake>,
        is_voice_enabled: bool,
        cx: &mut Context<Self>,
    ) {
        if self.channel_id() == Some(channel_id) {
            return;
        }
        let session = self.session.read(cx);
        let state = session.state();
        if !is_voice_enabled {
            self.problem = Some(VoiceProblem::Refused {
                channel_id,
                reason: mellow_protocol::VoiceJoinRefusal::VoiceUnavailable,
            });
            cx.notify();
            return;
        }
        self.problem = None;
        self.announcement = SharedString::default();
        // Who is already there is not announced as joining.
        self.call_participant_ids = if guild_id.is_none() {
            self.call_participant_ids_now(channel_id, cx)
        } else {
            Vec::new()
        };
        if self.call.is_none() {
            self.call = self.abandoned_start.take();
        }
        if self.call.is_some() {
            self.move_call(channel_id, guild_id, cx);
            cx.notify();
            return;
        }
        let (Some(gateway), Some(own_user_id), Some(host)) = (
            session.gateway_handle(),
            state.current_user().map(|user| user.id),
            session
                .rest_client()
                .map(|rest| rest.instance().host().to_owned()),
        ) else {
            return;
        };
        self.attempt += 1;
        let attempt = self.attempt;
        let settings = current_settings(cx);
        self.applied_settings = settings.clone();
        let store = person_settings_from_preferences(cx);

        let start = spawn_on_network_runtime(
            cx,
            start_engine(EngineStart {
                host,
                channel_id,
                own_user_id,
                settings: settings.clone(),
                toggles: self.toggles,
                devices: (self.devices)(),
                gateway,
                store: store.clone(),
            }),
        );
        // Detached, not kept: a start finishing after a leave still has to be stopped, with a
        // `voice_leave` (its offer may have gone out).
        cx.spawn(async move |this, cx| {
            let started = start.await.ok().flatten();
            let unclaimed = this
                .update(cx, |voice, cx| {
                    voice.take_started_engine(attempt, started, cx)
                })
                .unwrap_or_else(|_| None);
            if let Some(started) = unclaimed {
                stop_engine(started.engine, true);
            }
        })
        .detach();
        self.call = Some(Call {
            channel_id,
            guild_id,
            phase: CallPhase::Connecting,
            joined_at: None,
            round_trip: None,
            is_self_speaking: false,
            devices: DeviceNotices::default(),
            start_attempt: attempt,
            start_settings: settings,
            person_settings: store,
            engine: None,
            applied_bitrate: None,
            event_pump: None,
        });
        self.turned_up_user_ids.clear();
        self.apply_default_mutes(cx);
        cx.notify();
    }

    /// The engine started: kept if the call it was started for is still wanted, else handed back
    /// to be stopped.
    fn take_started_engine(
        &mut self,
        attempt: u64,
        started: Option<StartedEngine>,
        cx: &mut Context<Self>,
    ) -> Option<StartedEngine> {
        let is_wanted = self
            .call
            .as_ref()
            .is_some_and(|call| call.engine.is_none() && call.start_attempt == attempt);
        if !is_wanted {
            if self
                .abandoned_start
                .as_ref()
                .is_some_and(|call| call.start_attempt == attempt)
            {
                self.abandoned_start = None;
            }
            return started;
        }
        let Some(started) = started else {
            let channel_id = self.channel_id();
            self.call = None;
            self.is_push_to_talk_pressed = false;
            self.problem = channel_id.map(|channel_id| VoiceProblem::CouldNotStart { channel_id });
            cx.notify();
            return None;
        };
        let event_pump = Self::pump_engine_events(self.attempt, started.events, cx);
        let toggles = self.toggles;
        let is_monitoring = self.is_monitoring;
        if let Some(call) = self.call.as_mut() {
            let mut engine = started.engine;
            engine.set_monitoring(is_monitoring);
            // A move asked for while it started: the engine joined the first channel.
            if engine.channel_id() != call.channel_id {
                engine.move_to(call.channel_id);
            }
            // Toggles changed during the start never reached it: a mute must hold.
            engine.set_self_deafened(toggles.is_deafened());
            engine.set_self_muted(toggles.is_muted());
            call.engine = Some(engine);
            call.event_pump = event_pump;
            call.devices.is_input_device_missing = started.is_input_device_missing;
            call.devices.is_output_device_missing = started.is_output_device_missing;
            // Settings changed during the start were never applied to it.
            self.applied_settings = call.start_settings.clone();
        }
        if let Some(engine) = self.call.as_mut().and_then(|call| call.engine.as_mut()) {
            self.video.attach(engine, cx);
        }
        self.apply_channel_bitrate(cx);
        // The meter now reads the call's microphone: the test's is let go.
        self.microphone_test = None;
        self.apply_settings(cx);
        // The camera button needs to know whether there is a camera.
        self.refresh_cameras(cx);
        cx.notify();
        None
    }

    /// Brings the engine's events to the UI thread through a bounded channel, a burst at a time.
    fn pump_engine_events(
        attempt: u64,
        events: std::sync::mpsc::Receiver<VoiceSessionEvent>,
        cx: &mut Context<Self>,
    ) -> Option<Task<()>> {
        let (sender, mut receiver) = tokio::sync::mpsc::channel(VOICE_EVENT_QUEUE_CAPACITY);
        // The engine's channel is a blocking one: a small thread moves its events over. It ends
        // when the engine's threads drop their senders, or when the UI side is gone.
        let forward = move || {
            while let Ok(event) = events.recv() {
                if sender.blocking_send(event).is_err() {
                    break;
                }
            }
        };
        if let Err(error) = std::thread::Builder::new()
            .name("mellow-voice-events".into())
            .spawn(forward)
        {
            tracing::warn!(error = %error.kind(), "cannot start the voice event thread");
            return None;
        }
        Some(cx.spawn(async move |this, cx| {
            while let Some(first_event) = receiver.recv().await {
                let mut burst = vec![first_event];
                while let Ok(event) = receiver.try_recv() {
                    burst.push(event);
                }
                let is_gone = this
                    .update(cx, |voice, cx| {
                        if voice.attempt == attempt {
                            for event in burst {
                                voice.follow_engine(&event, cx);
                            }
                            cx.notify();
                        }
                    })
                    .is_err();
                if is_gone {
                    break;
                }
            }
        }))
    }

    fn follow_engine(&mut self, event: &VoiceSessionEvent, cx: &mut Context<Self>) {
        let Some(call) = self.call.as_mut() else {
            return;
        };
        let channel_id = call.channel_id;
        match event {
            VoiceSessionEvent::Connected => {
                call.phase = CallPhase::Connected;
                call.joined_at.get_or_insert_with(Instant::now);
                self.play_own_join(cx);
            }
            VoiceSessionEvent::PhaseChanged(phase) => {
                call.phase = match *phase {
                    VoicePhase::Connecting => CallPhase::Connecting,
                    VoicePhase::Connected => CallPhase::Connected,
                    VoicePhase::Reconnecting => CallPhase::Reconnecting,
                };
            }
            VoiceSessionEvent::RoundTrip(round_trip) => call.round_trip = Some(*round_trip),
            VoiceSessionEvent::SelfSpeaking(is_speaking) => call.is_self_speaking = *is_speaking,
            VoiceSessionEvent::DeviceUnavailable(AudioDirection::Input) => {
                call.devices.is_microphone_unavailable = true;
            }
            VoiceSessionEvent::DeviceUnavailable(AudioDirection::Output) => {
                call.devices.is_output_unavailable = true;
            }
            VoiceSessionEvent::JoinRefused(reason) => {
                let reason = *reason;
                self.end_with(VoiceProblem::Refused { channel_id, reason }, cx);
            }
            VoiceSessionEvent::Disconnected(reason) => {
                let reason = *reason;
                self.end_with(VoiceProblem::Disconnected { channel_id, reason }, cx);
            }
            VoiceSessionEvent::ConnectionFailed(problem) => {
                let problem = match *problem {
                    ConnectionProblem::NoAnswer => VoiceProblem::NoAnswer { channel_id },
                    ConnectionProblem::Unreachable => VoiceProblem::Unreachable { channel_id },
                    ConnectionProblem::ConnectionLost => {
                        VoiceProblem::ConnectionLost { channel_id }
                    }
                };
                self.end_with(problem, cx);
            }
            // Each of the camera and the screen checks the refusal is its own.
            VoiceSessionEvent::VideoRefused(_) | VoiceSessionEvent::VideoStoppedByServer => {
                self.note_video_stopped_by_server(event, cx);
                self.follow_screen_share_event(event, cx);
            }
            VoiceSessionEvent::ScreenShareEnded(_) => self.follow_screen_share_event(event, cx),
            VoiceSessionEvent::VideoPaused { user_id, is_paused } => {
                self.video.note_paused(*user_id, *is_paused);
            }
        }
    }

    /// The engine stopped by itself (it told the server when it had to).
    fn end_with(&mut self, problem: VoiceProblem, cx: &mut Context<Self>) {
        self.stop_call(false, cx);
        self.problem = Some(problem);
        cx.notify();
    }

    /// Leaves the call (the panel's Disconnect).
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        if self.call.is_none() {
            return;
        }
        self.stop_call(true, cx);
        self.play_cue_outside_a_call(VoiceCue::SelfLeave, cx);
        cx.notify();
    }

    /// The app quits: `voice_leave` is queued on the gateway now, since the engine's own thread
    /// would send it after the exit cut it short, and the engine stops without a cue. Returns the
    /// gateway that took it, to wait until it goes out.
    pub fn leave_before_quitting(&mut self, cx: &mut Context<Self>) -> Option<GatewayHandle> {
        self.call.as_ref()?;
        let gateway = self
            .session
            .read(cx)
            .gateway_handle()
            .filter(|gateway| gateway.send(ClientFrame::VoiceLeave));
        self.stop_call(false, cx);
        cx.notify();
        gateway
    }

    fn stop_call(&mut self, should_tell_the_server: bool, cx: &mut Context<Self>) {
        self.attempt += 1;
        self.turned_up_user_ids.clear();
        self.default_muted_user_ids.clear();
        self.is_push_to_talk_pressed = false;
        // Hearing the call's microphone ends with it; the settings' test keeps its own.
        if self.microphone_test.is_none() {
            self.is_monitoring = false;
        }
        self.announcement = SharedString::default();
        self.camera.end_with_call();
        self.video.end_call(cx);
        self.screen.end_call(cx);
        self.set_own_camera_tile_shown(false);
        match self.call.take() {
            Some(Call {
                engine: Some(engine),
                ..
            }) => stop_engine(engine, should_tell_the_server),
            // Still starting: kept aside, its engine is stopped (or reused) when it arrives.
            Some(call) if should_tell_the_server => self.abandoned_start = Some(call),
            Some(_) | None => {}
        }
    }

    /// Joins the channel or call of the problem again (its Try again).
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if let Some(problem) = self.problem.take() {
            let channel_id = problem.channel_id();
            if self
                .session
                .read(cx)
                .state()
                .direct_message_channel(channel_id)
                .is_some()
            {
                self.join_call(channel_id, cx);
            } else {
                self.join(channel_id, cx);
            }
        }
    }

    pub fn dismiss_problem(&mut self, cx: &mut Context<Self>) {
        self.problem = None;
        cx.notify();
    }

    // ---- The gateway and the state ----

    fn follow_gateway(&mut self, signal: &VoiceSignal, cx: &mut Context<Self>) {
        if let VoiceSignal::SessionEnded = signal {
            // Signed out: the gateway is gone, so nothing is sent.
            self.stop_call(false, cx);
            self.abandoned_start = None;
            self.problem = None;
            cx.notify();
            return;
        }
        let Some(engine) = self.engine() else {
            return;
        };
        match signal {
            VoiceSignal::Event(event) => engine.handle_gateway_event(event),
            VoiceSignal::Ready => engine.note_gateway_ready(),
            VoiceSignal::Resumed => engine.note_gateway_resumed(),
            VoiceSignal::SessionEnded => {}
        }
    }

    fn follow_state(&mut self, changes: &[StateChange], cx: &mut Context<Self>) {
        for change in changes {
            match *change {
                StateChange::VoiceParticipant {
                    guild_id,
                    user_id,
                    previous_channel_id,
                    channel_id,
                } => {
                    let change =
                        participant_change(previous_channel_id, channel_id, self.channel_id());
                    if let Some(change) = change {
                        self.note_peer_change(guild_id, user_id, change, cx);
                    }
                }
                StateChange::SoundPlayed {
                    channel_id,
                    user_id,
                    sound_id,
                } => self.note_sound_played(channel_id, user_id, sound_id, cx),
                StateChange::Call { channel_id } => self.note_call_change(channel_id, cx),
                // A block placed or lifted during a call changes who is off by default.
                StateChange::Relationships if self.call.is_some() => {
                    self.apply_default_mutes(cx);
                    cx.notify();
                }
                // A manager may change the channel's bitrate during the call.
                StateChange::Guilds if self.call.is_some() => self.apply_channel_bitrate(cx),
                _ => {}
            }
        }
    }

    /// The call goes to another place: video stays behind, and what depends on the place follows.
    fn move_call(
        &mut self,
        channel_id: Snowflake,
        guild_id: Option<Snowflake>,
        cx: &mut Context<Self>,
    ) {
        // Video never follows you into another channel, as on the web and Discord.
        if self.camera_phase() != CameraPhase::Off {
            self.stop_camera(cx);
        }
        self.stop_screen_share(cx);
        self.close_screen_picker(cx);
        if let Some(call) = self.call.as_mut() {
            // Connected: move there. Still starting: the start is retargeted, and the engine
            // moves when it is claimed.
            if let Some(engine) = call.engine.as_mut() {
                engine.move_to(channel_id);
            }
            call.channel_id = channel_id;
            call.guild_id = guild_id;
            call.phase = CallPhase::Connecting;
            call.round_trip = None;
            call.is_self_speaking = false;
        }
        // Another place: the default mute of blocked people follows, both ways.
        self.turned_up_user_ids.clear();
        self.apply_default_mutes(cx);
        self.apply_channel_bitrate(cx);
    }

    /// Gives the engine the joined channel's Opus bitrate when it changed (ADR-0066): a server
    /// channel's own, the default in a conversation's call or from an older server.
    fn apply_channel_bitrate(&mut self, cx: &mut Context<Self>) {
        let bitrate = self.call.as_ref().map(|call| {
            call.guild_id
                .and_then(|_| self.session.read(cx).state().guild_channel(call.channel_id))
                .and_then(|channel| channel.bitrate)
                .unwrap_or(mellow_protocol::DEFAULT_VOICE_BITRATE)
        });
        let Some(call) = self.call.as_mut() else {
            return;
        };
        let (Some(engine), Some(bitrate)) = (call.engine.as_ref(), bitrate) else {
            return;
        };
        if call.applied_bitrate != Some(bitrate) {
            engine.set_voice_bitrate(bitrate);
            call.applied_bitrate = Some(bitrate);
        }
    }

    /// Someone else came into or left the call: an announcement and a cue (their join sound, when
    /// they have one, replaces the join cue).
    fn note_peer_change(
        &mut self,
        guild_id: Snowflake,
        user_id: Snowflake,
        change: ParticipantChange,
        cx: &mut Context<Self>,
    ) {
        let state = self.session.read(cx).state();
        let is_me = state.current_user().is_some_and(|user| user.id == user_id);
        if is_me || self.phase() != Some(CallPhase::Connected) {
            return;
        }
        let strings = crate::i18n::strings(cx);
        let name = state
            .members(guild_id)
            .iter()
            .find(|member| member.user.id == user_id)
            .map_or_else(
                || strings.voice().someone().to_owned(),
                |member| {
                    mellow_client_core::shared_logic::format::display_name(&member.user).to_owned()
                },
            );
        let channel_name = self
            .channel_id()
            .and_then(|channel_id| state.guild_channel(channel_id))
            .map(|channel| channel.name.clone())
            .unwrap_or_default();
        self.announcement = match change {
            ParticipantChange::Joined => strings.voice().peer_joined(&name, &channel_name),
            ParticipantChange::Left => strings.voice().peer_left(&name, &channel_name),
        }
        .into();
        match change {
            ParticipantChange::Joined => self.play_peer_join(guild_id, user_id, cx),
            ParticipantChange::Left => self.play_call_cue(VoiceCue::PeerLeave),
        }
        cx.notify();
    }

    /// The people of the conversation's call the user is in, as the state has them now.
    fn call_participant_ids_now(&self, conversation_id: Snowflake, cx: &App) -> Vec<Snowflake> {
        self.session
            .read(cx)
            .state()
            .call(conversation_id)
            .map(|call| {
                call.participants
                    .iter()
                    .map(|participant| participant.user_id)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// `CALL_CREATE`, `CALL_UPDATE` or `CALL_DELETE` of the call the user is in: others joining
    /// and leaving are read out with the voice channels' cues, and the user's own entry gone while
    /// connected means the instance dropped them, which the engine treats as a lost voice state.
    fn note_call_change(&mut self, channel_id: Snowflake, cx: &mut Context<Self>) {
        if self.call_conversation_id() != Some(channel_id) {
            return;
        }
        let now = self.call_participant_ids_now(channel_id, cx);
        let before = std::mem::replace(&mut self.call_participant_ids, now.clone());
        let state = self.session.read(cx).state();
        let Some(own_user_id) = state.current_user().map(|user| user.id) else {
            return;
        };
        if is_own_call_entry_dropped(&before, &now, own_user_id)
            && let Some(engine) = self.engine()
        {
            // A call has no voice states: its participant list stands in for one.
            engine.handle_gateway_event(&mellow_protocol::GatewayEvent::VoiceStateDelete {
                guild_id: channel_id,
                channel_id,
                user_id: own_user_id,
            });
        }
        if self.phase() != Some(CallPhase::Connected) {
            return;
        }
        let strings = crate::i18n::strings(cx);
        let conversation = state.direct_message_channel(channel_id);
        let name_of = |user_id: Snowflake| {
            conversation
                .and_then(|conversation| {
                    conversation
                        .recipients
                        .iter()
                        .find(|recipient| recipient.id == user_id)
                })
                .map_or_else(
                    || strings.voice().someone().to_owned(),
                    |person| {
                        mellow_client_core::shared_logic::format::display_name(person).to_owned()
                    },
                )
        };
        let joined: Vec<String> = now
            .iter()
            .filter(|user_id| **user_id != own_user_id && !before.contains(user_id))
            .map(|user_id| name_of(*user_id))
            .collect();
        let left: Vec<String> = before
            .iter()
            .filter(|user_id| **user_id != own_user_id && !now.contains(user_id))
            .map(|user_id| name_of(*user_id))
            .collect();
        for name in &joined {
            self.announcement = strings.calls().peer_joined(name).into();
            self.play_call_cue(VoiceCue::PeerJoin);
        }
        for name in &left {
            self.announcement = strings.calls().peer_left(name).into();
            self.play_call_cue(VoiceCue::PeerLeave);
        }
        if !joined.is_empty() || !left.is_empty() {
            cx.notify();
        }
    }

    // ---- Toggles ----

    /// The microphone toggle (the user card, Ctrl+Shift+M).
    pub fn toggle_microphone(&mut self, cx: &mut Context<Self>) {
        let mut toggles = self.toggles;
        toggles.set_muted(!toggles.is_muted());
        self.set_toggles(toggles, cx);
        self.play_cue(
            if toggles.is_muted() {
                VoiceCue::Mute
            } else {
                VoiceCue::Unmute
            },
            cx,
        );
    }

    /// The headset toggle (the user card, Ctrl+Shift+D): deafening also mutes.
    pub fn toggle_deafened(&mut self, cx: &mut Context<Self>) {
        let mut toggles = self.toggles;
        toggles.set_deafened(!toggles.is_deafened());
        self.set_toggles(toggles, cx);
        if toggles.is_deafened() {
            self.stop_soundboard_sounds(SoundboardSoundsToStop::All);
        }
        self.play_cue(
            if toggles.is_deafened() {
                VoiceCue::Deafen
            } else {
                VoiceCue::Undeafen
            },
            cx,
        );
    }

    fn set_toggles(&mut self, toggles: VoiceToggles, cx: &mut Context<Self>) {
        self.toggles = toggles;
        if let Some(engine) = self.call.as_mut().and_then(|call| call.engine.as_mut()) {
            // Deafen first: its own rule may touch the microphone, which is then set exactly.
            engine.set_self_deafened(toggles.is_deafened());
            engine.set_self_muted(toggles.is_muted());
        }
        let stored = stored_toggles(toggles);
        change_preferences(cx, move |preferences| preferences.voice_toggles = stored);
        cx.notify();
    }

    // ---- Push-to-talk ----

    /// The push-to-talk key went down (repeats included): the microphone opens while in a call.
    /// Called by the in-window handler and by a global listener.
    pub fn press_push_to_talk(&mut self, cx: &mut Context<Self>) {
        let settings = current_settings(cx);
        if settings.input_mode != VoiceInputMode::PushToTalk || self.is_push_to_talk_pressed {
            return;
        }
        let Some(engine) = self.engine() else {
            return;
        };
        engine.set_push_to_talk_pressed(true);
        if settings.are_push_to_talk_sounds_on && !self.toggles.is_muted() {
            engine.play_cue(VoiceCue::PushToTalkPress);
        }
        self.is_push_to_talk_pressed = true;
    }

    /// The key came up, or the window lost focus with it held; the engine closes the
    /// microphone after the release delay.
    pub fn release_push_to_talk(&mut self, cx: &mut Context<Self>) {
        if !self.is_push_to_talk_pressed {
            return;
        }
        self.is_push_to_talk_pressed = false;
        let settings = current_settings(cx);
        if let Some(engine) = self.engine() {
            engine.set_push_to_talk_pressed(false);
            if settings.are_push_to_talk_sounds_on && !self.toggles.is_muted() {
                engine.play_cue(VoiceCue::PushToTalkRelease);
            }
        }
    }

    /// A key went down in the window; true when it must not type (a character key held for
    /// push-to-talk). Nothing happens while the settings' recorder takes the key.
    pub fn push_to_talk_key_down(
        &mut self,
        key: &str,
        key_char: Option<&str>,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(code) = code_of_toolkit_key(key) else {
            return false;
        };
        let settings = current_settings(cx);
        // The toolkit names Space "space": the typed character tells a character key.
        let is_character_key = is_character_key(
            key_char.unwrap_or_default(),
            modifiers.control || modifiers.platform || modifiers.alt,
        );
        match push_to_talk_key_down(
            &settings,
            self.engine().is_some(),
            &code,
            is_character_key,
            self.is_recording_push_to_talk_key,
        ) {
            PushToTalkKeyEffect::Press { should_swallow } => {
                self.press_push_to_talk(cx);
                should_swallow
            }
            PushToTalkKeyEffect::Release | PushToTalkKeyEffect::Nothing => false,
        }
    }

    /// A key came up in the window, wherever focus went meanwhile.
    pub fn push_to_talk_key_up(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(code) = code_of_toolkit_key(key) else {
            return;
        };
        let settings = current_settings(cx);
        if push_to_talk_key_up(&settings, self.engine().is_some(), &code)
            == PushToTalkKeyEffect::Release
        {
            self.release_push_to_talk(cx);
        }
    }

    /// Modifier keys pressed or released alone: the toolkit reports them as a state change.
    pub fn push_to_talk_modifiers_changed(&mut self, modifiers: Modifiers, cx: &mut Context<Self>) {
        let previous = std::mem::replace(&mut self.held_modifiers, modifiers);
        let settings = current_settings(cx);
        let is_in_call = self.engine().is_some();
        for (modifier, was_held, is_held) in [
            (ModifierKey::Control, previous.control, modifiers.control),
            (ModifierKey::Shift, previous.shift, modifiers.shift),
            (ModifierKey::Alt, previous.alt, modifiers.alt),
            (ModifierKey::Meta, previous.platform, modifiers.platform),
        ] {
            let code = code_of_modifier(modifier);
            if is_held && !was_held {
                if let PushToTalkKeyEffect::Press { .. } = push_to_talk_key_down(
                    &settings,
                    is_in_call,
                    code,
                    false,
                    self.is_recording_push_to_talk_key,
                ) {
                    self.press_push_to_talk(cx);
                }
            } else if was_held
                && !is_held
                && push_to_talk_key_up(&settings, is_in_call, code) == PushToTalkKeyEffect::Release
            {
                self.release_push_to_talk(cx);
            }
        }
    }

    /// The global listener heard the key go down or up, in any app. Pressing again while the
    /// in-window handler already pressed does nothing.
    pub fn global_push_to_talk_key_changed(&mut self, is_pressed: bool, cx: &mut Context<Self>) {
        self.global_push_to_talk_key.is_held = is_pressed;
        if is_pressed {
            self.press_push_to_talk(cx);
        } else {
            self.global_push_to_talk_key.has_reported_release = true;
            self.release_push_to_talk(cx);
        }
    }

    /// The global listener let the key go (left the call, another mode or key): a key it held
    /// would never come up.
    pub fn global_push_to_talk_unbound(&mut self, cx: &mut Context<Self>) {
        self.global_push_to_talk_key = GlobalPushToTalkKey::default();
        self.release_push_to_talk(cx);
    }

    /// The window lost focus: a held key would never come up here, unless the global listener
    /// holds it and has shown it hears releases wherever focus went.
    pub fn window_deactivated(&mut self, cx: &mut Context<Self>) {
        self.held_modifiers = Modifiers::default();
        let key = self.global_push_to_talk_key;
        if !(key.is_held && key.has_reported_release) {
            self.release_push_to_talk(cx);
        }
    }

    // ---- Per person ----

    /// Their volume, for the reader only (0 to 200 %). Stored, without the call's default mute.
    pub fn set_person_volume(
        &mut self,
        user_id: Snowflake,
        volume_percent: u32,
        cx: &mut Context<Self>,
    ) {
        let setting = PersonVoiceSetting {
            volume_percent: volume_percent.min(MAXIMUM_VOLUME_PERCENT),
            ..Self::stored_person_setting(user_id, cx).unwrap_or_default()
        };
        self.store_person_setting(user_id, setting, cx);
    }

    /// Their local mute ("Mute for me"). Turning up someone muted by default in a call, or
    /// muting them again, lasts for the call and is never stored.
    pub fn toggle_person_muted(&mut self, user_id: Snowflake, cx: &mut Context<Self>) {
        let base = Self::stored_person_setting(user_id, cx).unwrap_or_default();
        let is_blocked_in_call = self.call_conversation_id().is_some()
            && self
                .session
                .read(cx)
                .state()
                .is_muted_by_default_in_calls(user_id);
        if is_blocked_in_call && !base.is_locally_muted {
            if !self.turned_up_user_ids.remove(&user_id) {
                self.turned_up_user_ids.insert(user_id);
            }
            let setting = self.effective_person_setting(user_id, cx);
            self.push_person_setting(user_id, setting);
            if setting.is_locally_muted {
                self.stop_soundboard_sounds(SoundboardSoundsToStop::PlayedBy(user_id));
            }
            cx.notify();
            return;
        }
        let setting = PersonVoiceSetting {
            is_locally_muted: !base.is_locally_muted,
            ..base
        };
        self.store_person_setting(user_id, setting, cx);
        if setting.is_locally_muted {
            self.stop_soundboard_sounds(SoundboardSoundsToStop::PlayedBy(user_id));
        }
    }

    /// Keeps the reader's choice, and hands the engine what it means now.
    fn store_person_setting(
        &mut self,
        user_id: Snowflake,
        setting: PersonVoiceSetting,
        cx: &mut Context<Self>,
    ) {
        change_preferences(cx, move |preferences| {
            preferences.set_voice_person(user_id, setting);
        });
        let effective = if self.is_muted_by_default_now(user_id, cx) {
            PersonVoiceSetting {
                is_locally_muted: true,
                ..setting
            }
        } else {
            setting
        };
        self.push_person_setting(user_id, effective);
        cx.notify();
    }

    // ---- Settings and sounds ----

    fn follow_preferences(&mut self, cx: &mut Context<Self>) {
        let Some(stored) = preferences(cx).map(|preferences| preferences.voice_toggles) else {
            return;
        };
        if !self.has_read_stored_toggles {
            self.has_read_stored_toggles = true;
            self.toggles = VoiceToggles::new(
                stored.is_microphone_muted,
                stored.is_deafened,
                stored.was_microphone_muted_before_deafening,
            );
            if let Some(engine) = self.call.as_mut().and_then(|call| call.engine.as_mut()) {
                engine.set_self_deafened(self.toggles.is_deafened());
                engine.set_self_muted(self.toggles.is_muted());
            }
            cx.notify();
        }
        self.apply_settings(cx);
    }

    /// Applies what changed in the settings to the call, the sounds and the attachments.
    fn apply_settings(&mut self, cx: &mut Context<Self>) {
        let next = current_settings(cx);
        let previous = std::mem::replace(&mut self.applied_settings, next.clone());
        if next.output_device_id != previous.output_device_id {
            if let Some(player) = self.sound_player.as_ref() {
                player.set_output_device(next.output_device_id.clone());
            }
            crate::attachment_audio::follow_voice_output_device(next.output_device_id.clone(), cx);
        }
        let mode_changed = next.input_mode != previous.input_mode
            || next.push_to_talk_key != previous.push_to_talk_key;
        if mode_changed {
            self.release_push_to_talk(cx);
        }
        if next.camera_device_id != previous.camera_device_id {
            self.follow_camera_device(cx);
        }
        if let Some(test) = self.microphone_test.as_ref() {
            if next.input_device_id != previous.input_device_id {
                test.set_input_device(next.input_device_id.clone());
            }
            if next.output_device_id != previous.output_device_id {
                test.set_output_device(next.output_device_id.clone());
            }
            if processing_of(&next) != processing_of(&previous) {
                test.set_processing(processing_of(&next));
            }
        }
        let Some(call) = self.call.as_mut() else {
            return;
        };
        if next.input_device_id != previous.input_device_id {
            call.devices.is_input_device_missing = false;
            call.devices.is_microphone_unavailable = false;
        }
        if next.output_device_id != previous.output_device_id {
            call.devices.is_output_device_missing = false;
            call.devices.is_output_unavailable = false;
        }
        let Some(engine) = call.engine.as_ref() else {
            return;
        };
        if next.input_device_id != previous.input_device_id {
            engine.set_input_device(next.input_device_id.clone());
        }
        if next.output_device_id != previous.output_device_id {
            engine.set_output_device(next.output_device_id.clone());
        }
        if input_mode_of(&next) != input_mode_of(&previous) {
            engine.set_input_mode(input_mode_of(&next));
        }
        if processing_of(&next) != processing_of(&previous) {
            engine.set_processing(processing_of(&next));
        }
        if next.output_volume_percent != previous.output_volume_percent {
            engine.set_output_volume(gain_of_percent(next.output_volume_percent));
        }
        if next.soundboard_volume_percent != previous.soundboard_volume_percent {
            engine.set_soundboard_volume(gain_of_percent(next.soundboard_volume_percent));
        }
    }

    /// Through the call when there is one, where the echo canceller hears it.
    fn play_cue(&mut self, cue: VoiceCue, cx: &mut Context<Self>) {
        match self.engine() {
            Some(engine) => engine.play_cue(cue),
            None => self.play_cue_outside_a_call(cue, cx),
        }
    }

    fn play_cue_outside_a_call(&mut self, cue: VoiceCue, cx: &App) {
        if let Some(player) = self.sound_player(cx) {
            player.play_cue(cue);
        }
    }

    fn play_notification_chime(&mut self) {
        if let Some(engine) = self.engine() {
            engine.play_notification_chime();
            return;
        }
        let output_device_id = self.applied_settings.output_device_id.clone();
        if let Some(player) = self.sound_player_on(output_device_id) {
            player.play_notification_chime();
        }
    }

    /// An interface sound (`crate::interface_sounds`): through the call when there is one, else
    /// on the chosen output, at full level like the chime (the files are levelled quietly).
    pub fn play_interface_sound(&mut self, sound: LocalSound, cx: &App) {
        if let Some(engine) = self.engine() {
            engine.play_interface_sound(sound);
            return;
        }
        if let Some(player) = self.sound_player(cx) {
            player.play(sound, 1.0);
        }
    }

    /// A call's ringtone or waiting tone (ADR-0062), as long as the call may still ring, at the
    /// voice output volume, on the sound player's call channel: outside the call's engine, so
    /// others never hear it, and stopped only by `stop_call_sounds`.
    pub fn play_looped_call_sound(&mut self, samples: LocalSound, cx: &App) {
        let gain = gain_of_percent(current_settings(cx).output_volume_percent);
        if let Some(player) = self.sound_player(cx) {
            player.play_call_sound(samples, gain);
        }
        #[cfg(test)]
        {
            self.call_sound_counts.started += 1;
        }
    }

    /// A short call cue, played to its end: through the call during one, so the echo canceller
    /// hears it.
    pub fn play_call_cue_sound(&mut self, samples: LocalSound, cx: &App) {
        if let Some(engine) = self.engine() {
            engine.play_soundboard_sound(samples, mellow_media::SoundboardPlayer::Preview);
            return;
        }
        let gain = gain_of_percent(current_settings(cx).output_volume_percent);
        if let Some(player) = self.sound_player(cx) {
            player.play(samples, gain);
        }
    }

    /// Stops the ringtone and the waiting tone.
    pub fn stop_call_sounds(&mut self) {
        if let Some(player) = self.sound_player.as_ref() {
            player.stop_call_sounds();
        }
        #[cfg(test)]
        {
            self.call_sound_counts.stopped += 1;
        }
    }

    /// How many looped call sounds were started and stopped, for tests.
    #[cfg(test)]
    pub(crate) fn call_sound_counts(&self) -> CallSoundCounts {
        self.call_sound_counts
    }

    fn sound_player(&mut self, cx: &App) -> Option<&SoundPlayer> {
        self.sound_player_on(current_settings(cx).output_device_id)
    }

    /// The sound player, started on the chosen output the first time.
    fn sound_player_on(&mut self, output_device_id: Option<String>) -> Option<&SoundPlayer> {
        if self.sound_player.is_none() {
            match SoundPlayer::new((self.devices)()) {
                Ok(player) => {
                    player.set_output_device(output_device_id);
                    self.sound_player = Some(player);
                }
                Err(error) => {
                    tracing::warn!(error = %error.kind(), "cannot start the sound player");
                }
            }
        }
        self.sound_player.as_ref()
    }
}

/// The device sentences the panel shows during a call.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // Four independent notices.
pub struct DeviceNotices {
    pub is_input_device_missing: bool,
    pub is_output_device_missing: bool,
    pub is_microphone_unavailable: bool,
    pub is_output_unavailable: bool,
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod screen_share_tests;

#[cfg(test)]
#[path = "call_tests.rs"]
mod call_tests;
