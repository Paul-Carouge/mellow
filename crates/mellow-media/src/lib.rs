//! The desktop client's voice engine (ADR-0051), without UI: a `str0m` WebRTC peer speaking the
//! server's exact offer shape, audio devices behind a trait, microphone processing (echo
//! cancellation, noise suppression, gain), Opus, jitter buffers with loss concealment and drift
//! steering, mixing, voice activity and push-to-talk, the voice enhancement, reconnection as the
//! web client does it, voice cues, the message chime, soundboard playback and audio attachments.
//!
//! Threads: a network thread owns the UDP socket, the peer and the connection's state machine
//! (a new socket and peer per offer); an audio thread owns the codecs,
//! the processing and the engine's end of the devices' ring buffers; device callbacks only move
//! samples through wait-free ring buffers. Video: an encoding thread turns the camera's or
//! screen's pictures into three VP8 simulcast layers (libvpx, built from source by `build.rs`),
//! and one decoding thread per watched slot turns received frames (VP8, or H.264 where the
//! system decodes it: `VideoToolbox`, FFmpeg on Linux, Media Foundation on Windows) into
//! pictures for the interface. Screen sharing (ADR-0054) captures through each system's own
//! interface and, on Linux with VA-API, encodes H.264 on the GPU instead.

mod audio_engine;
mod audio_format;
mod camera;
#[cfg(any(target_os = "linux", test))]
mod camera_conversion;
#[cfg(target_os = "linux")]
mod camera_linux;
// AVFoundation is reached only through `unsafe` Objective-C calls; each states its invariant.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod camera_macos;
// Media Foundation, reached through `unsafe` COM calls; each states its invariant.
#[cfg(windows)]
#[allow(unsafe_code)]
mod camera_windows;
mod clip_decoder;
mod clip_player;
mod codec;
mod connection;
mod devices;
mod enhancement;
// YouTube's fragmented picture tracks, read for `VideoToolbox` on macOS (ADR-0063).
#[cfg(any(target_os = "macos", test))]
mod fragmented_mp4;
mod h264;
#[cfg(target_os = "linux")]
mod h264_encoder_linux;
// FFmpeg's C API, reached through `unsafe` calls; each states its invariant.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
mod h264_ffmpeg;
// Media Foundation's H.264 decoder, reached through `unsafe` COM calls; each states its invariant.
#[cfg(windows)]
#[allow(unsafe_code)]
mod h264_media_foundation;
// VideoToolbox and CoreMedia, reached through `unsafe` calls; each states its invariant.
#[cfg(any(target_os = "linux", test))]
mod h264_stream;
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod h264_videotoolbox;
mod input_gate;
mod jitter_buffer;
// The offline voice bench (`examples/voice_bench.rs`, `docs/voice-quality-bench.md`), never built
// into the desktop. Raw libopus calls reach the decoder's complexity and DRED, which the `opus`
// crate does not expose; each states its invariant.
#[cfg(feature = "voice-lab")]
#[doc(hidden)]
#[allow(unsafe_code)]
pub mod lab;
mod level;
mod microphone_test;
mod mixer;
mod offer;
mod person_settings;
mod playback;
mod processing;
mod resampling;
mod screen_capture;
#[cfg(target_os = "linux")]
mod screen_capture_linux;
#[cfg(target_os = "linux")]
mod screen_capture_wayland;
// MIT-SHM's shared segment is System V memory reached through `libc`; each block states its
// invariant.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
mod screen_capture_x11;
// ScreenCaptureKit is reached only through `unsafe` Objective-C calls; each states its invariant.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod screen_capture_macos;
// Windows.Graphics.Capture, Direct3D 11 and GDI, reached through `unsafe` calls; each states its
// invariant.
#[cfg(windows)]
#[allow(unsafe_code)]
mod screen_capture_windows;
mod screen_sound;
// WASAPI's process loopback, reached through `unsafe` COM calls; each states its invariant.
#[cfg(windows)]
#[allow(unsafe_code)]
mod screen_sound_windows;
mod session;
mod simulcast;
mod sound_player;
mod sound_source;
mod sound_waveform;
mod soundboard;
mod sounds;
mod time_stretch;
mod transport;
mod uplink;
mod video_compression;
// FFmpeg's C API, reached through `unsafe` calls; each states its invariant.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
mod remote_file;
mod remote_media;
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
mod video_compression_linux;
// AVFoundation, reached through `unsafe` Objective-C calls; each states its invariant.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod video_compression_macos;
mod video_file;
// FFmpeg's C API, reached through `unsafe` calls; each states its invariant.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
mod video_file_ffmpeg;
// AVFoundation, reached through `unsafe` Objective-C calls; each states its invariant.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod video_file_macos;
// Media Foundation's source reader, reached through `unsafe` COM calls; each states its
// invariant.
#[cfg(windows)]
#[allow(unsafe_code)]
mod video_file_windows;
mod video_frame;
#[cfg(feature = "video-lab")]
#[doc(hidden)]
pub mod video_lab;
mod video_receiver;
mod video_sender;
mod vp8;
mod watch_list;
// COM and Media Foundation start-up, reached through `unsafe` calls; each states its invariant.
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_media_foundation;
// Direct3D 11's video processor, reached through `unsafe` calls; each states its invariant.
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_video_processor;

pub use camera::{
    CameraDescription, CameraError, CameraFeed, Cameras, RunningCapture, SyntheticCameras,
    SystemCameras,
};
pub use clip_decoder::{ClipError, PLAYABLE_ATTACHMENT_AUDIO_TYPES};
pub use clip_player::{ClipClock, ClipPhase, ClipPlayer, ClipStart, ClipStatus};
pub use codec::CodecError;
pub use connection::{ConnectionProblem, VoicePhase};
pub use devices::{
    AudioDeviceDescription, AudioDeviceError, AudioDevices, CaptureStream, DeviceListing,
    PlaybackProbe, PlaybackStream, RunningStream, StreamFormat, SyntheticAudioDevices,
    SyntheticSound, SystemAudioDevices,
};
pub use enhancement::{
    EqualizerDecibels, MAXIMUM_EQUALIZER_DECIBELS, MINIMUM_EQUALIZER_DECIBELS,
    VoiceEnhancementPreset,
};
pub use h264::decodes_video_codec;
pub use input_gate::{
    DEFAULT_PUSH_TO_TALK_RELEASE_DELAY, DEFAULT_SENSITIVITY_DECIBELS, InputMode,
    MAXIMUM_PUSH_TO_TALK_RELEASE_DELAY, MAXIMUM_SENSITIVITY_DECIBELS, MINIMUM_SENSITIVITY_DECIBELS,
    Sensitivity,
};
pub use microphone_test::{MicrophoneTest, MicrophoneTestOptions};
pub use mixer::MAXIMUM_VOLUME;
pub use offer::{OfferError, ReceiveSlotKind};
pub use person_settings::{
    InMemoryPersonVoiceSettings, PersonSoundSource, PersonVoiceSetting, PersonVoiceSettingsStore,
};
pub use processing::{NoiseSuppressionMode, ProcessingSettings};
pub use remote_media::{RemoteTrack, is_allowed_stream_url};
pub use resampling::ResamplingError;
pub use screen_capture::{
    RunningScreenCapture, ScreenCaptureError, ScreenChoice, ScreenPicker, ScreenShare,
    ScreenShareContext, ScreenSourceDescription, ScreenSourceKind, ScreenSources, ShareSound,
    ShareSoundState, SoundApplication, SyntheticScreens, SystemScreenSources,
};
pub use screen_sound::ScreenSoundInput;
pub use session::{
    AudioDirection, GOOD_ROUND_TRIP, LatencyQuality, MEDIUM_ROUND_TRIP, ScreenShareEnd,
    ScreenShareStarter, VoiceSession, VoiceSessionError, VoiceSessionEvent, VoiceSessionOptions,
    VoiceSignalling, VoiceToggles, WatchedVideo, is_voice_session_event, latency_quality,
};
pub use simulcast::{ScreenShareQuality, VideoSourceKind};
pub use sound_player::SoundPlayer;
pub use sound_source::{MAXIMUM_SOUND_SOURCE_SECONDS, SoundSourceError, decode_sound_source};
pub use sound_waveform::{
    MAXIMUM_WAVEFORM_SOURCE_BYTES, MAXIMUM_WAVEFORM_SOURCE_SECONDS, SoundWaveform, WaveformError,
    sound_waveform,
};
pub use soundboard::{
    DEFAULT_SOUNDBOARD_VOLUME, MAXIMUM_SOUND_FILE_BYTES, MAXIMUM_SOUNDBOARD_VOLUME, SoundCache,
    SoundboardError, decode_canonical_wav, download_sound, soundboard_gain,
};
pub use sounds::{
    LocalSound, SoundboardPlayer, SoundboardSoundsToStop, VoiceCue, render_notification_chime,
};
pub use video_compression::{
    KeepOriginalReason, VideoCompressionCancelled, VideoCompressionOutcome,
    can_compress_videos_here, compress_video, compressed_video_file_name,
    is_compressible_video_file_name,
};
pub use video_file::{
    MAXIMUM_SHOWN_VIDEO_SIZE, PLAYABLE_ATTACHMENT_VIDEO_TYPES, VideoClock, VideoContainer,
    VideoStream, VideoStreamPhase, VideoStreamStatus, VideoTiming, plays_video_type,
    video_container,
};
pub use video_frame::{CapturedFrame, CapturedPixelFormat, DecodedPixelFormat, DecodedVideoFrame};
pub use video_receiver::VideoFrames;
pub use video_sender::{EncodedVideoInput, EncoderRequests, VideoInput};
