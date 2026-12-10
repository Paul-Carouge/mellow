// This tab's voice connection (ADR-0030): one RTCPeerConnection to the instance's SFU, signalled
// over the gateway. One send m-line, then `VOICE_RECEIVE_SLOTS` receive m-lines the server fills
// with whoever speaks, so people coming and going never renegotiate. Non-trickle: the offer leaves
// once ICE gathering is complete. The browser objects (peer, tracks, audio outputs) live in plain
// fields, out of Svelte's proxies; only what the interface shows is reactive.

import {
  type ClientFrame,
  type SimulcastLayer,
  type Snowflake,
  type VideoCodec,
  type VideoTileSize,
  SCREEN_SOUND_RECEIVE_SLOTS,
  VIDEO_RECEIVE_SLOTS,
  VOICE_RECEIVE_SLOTS,
  type VoiceDisconnectReason,
  type VoiceJoinRefusal,
  type VoiceVideoRefusal,
} from "./protocol";
import {
  type CodecPreferences,
  DEFAULT_SCREEN_SHARE_QUALITY,
  isScreenShareQuality,
  readScreenSoundDeviceId,
  SCREEN_SHARE_QUALITY_STORAGE_KEY,
  SCREEN_SOUND_DEVICE_STORAGE_KEY,
  type ScreenShareProblem,
  type ScreenShareQuality,
  type ScreenSoundDevice,
  type ScreenSoundNotice,
  STREAM_SOUND_LEVEL_THRESHOLD,
  STREAM_SOUND_SAMPLE_INTERVAL_MILLISECONDS,
  STREAM_SOUND_SETTINGS_STORAGE_KEY,
  type StreamSoundStatus,
  screenCaptureConstraints,
  screenEncodings,
  screenShareProblemOf,
  screenSoundDevicesOf,
  streamSoundStatus,
  withActiveLayers,
  withQuality,
} from "./screen-share";
import {
  CAMERA_DEVICE_STORAGE_KEY,
  type CameraDevice,
  type CameraProblem,
  cameraEncodings,
  cameraProblemOf,
  readCameraDeviceId,
  withTargetsOf,
} from "./camera";
import { type MicrophoneProblem, microphoneProblemOf, roundTripMillisecondsOf, waitForIceGathering } from "./voice";
import {
  type MicrophoneChoice,
  type MicrophoneProcessing,
  type NoiseSuppressorProblem,
  isMicrophoneReopenNeeded,
  microphoneChoiceOf,
  microphoneProcessingOf,
  noiseSuppressorProblemOf,
  processingStagesOf,
} from "./voice-processing";
import {
  type AudioDevice,
  DEFAULT_PERSON_VOICE_SETTING,
  type EqualizerDecibels,
  type PersonVoiceSetting,
  type VoiceSettings,
  decibelsOfLevel,
  isRememberedDevicePresent,
  playbackGain,
  readPersonVoiceSettings,
  readVoiceSettings,
  writePersonVoiceSettings,
  writeVoiceSettings,
} from "./voice-settings";
import { type VoiceToggles, readVoiceToggles, toggleDeafened, toggleMicrophone, writeVoiceToggles } from "./voice-toggles";

/** ICE gathering usually completes in a few milliseconds against an ICE-lite server with no STUN. */
const ICE_GATHERING_TIMEOUT_MILLISECONDS = 1_000;
/** From the offer sent to audio flowing: past it, the instance did not answer or its UDP port is unreachable. */
const MEDIA_CONNECT_TIMEOUT_MILLISECONDS = 15_000;
/** ICE `disconnected` often heals by itself; past this it counts as lost. */
const ICE_DISCONNECTED_GRACE_MILLISECONDS = 3_000;
/** An empty `VOICE_VIDEO_LAYERS` this soon after a camera or screen started belongs to the video stopped before it. */
const VIDEO_RESTART_GRACE_MILLISECONDS = 2_000;
/**
 * Watch lists sent this close together are merged into one: the instance takes at most 30 every
 * 10 s and drops the rest without a word, and a speaker view changes its list at each new speaker.
 */
const WATCH_LIST_MINIMUM_INTERVAL_MILLISECONDS = 400;
/** Silent attempts in a row before the panel says the connection is lost. */
const MAXIMUM_RECONNECT_ATTEMPTS = 5;
/**
 * The server dropped this user's voice state (a resume after a long break): a fresh offer follows
 * unless `VOICE_DISCONNECTED` says why meanwhile, whatever order the two frames come in.
 */
const OWN_STATE_DROPPED_GRACE_MILLISECONDS = 1_000;
const ROUND_TRIP_SAMPLE_INTERVAL_MILLISECONDS = 2_000;
/** Often enough for the manual sensitivity gate to open on the first syllable. */
const LEVEL_SAMPLE_INTERVAL_MILLISECONDS = 20;
/** RMS of the microphone's samples (0 to 1) above which you count as speaking. */
const SPEAKING_LEVEL_THRESHOLD = 0.02;
/** Short pauses between words keep the ring on. */
const SPEAKING_HOLD_MILLISECONDS = 300;
/**
 * RNNoise's first download and compile (about 155 KB) never holds a join longer than this: past
 * it, that microphone uses the browser's filter, and the next one waits for RNNoise again.
 */
const NOISE_SUPPRESSOR_LOAD_TIMEOUT_MILLISECONDS = 3_000;
/**
 * Without a hint of voice (a voice channel pointed at or focused), RNNoise loads this long after the
 * shell starts: out of the start's downloads and main thread, still ahead of most first joins.
 */
export const NOISE_SUPPRESSOR_PRELOAD_DELAY_MILLISECONDS = 60_000;
/** The manual sensitivity gate stays open this long after the level falls under the threshold. */
const SENSITIVITY_GATE_HOLD_MILLISECONDS = 250;

/**
 * shortcut: the manual gate reads the level from a main-thread timer, which hidden tabs throttle,
 * so the gate stays open there (Opus DTX and the server's speaking detection handle silence).
 * Upgrade by gating in an AudioWorklet of our own (the CSP allows worklets and WebAssembly since
 * ADR-0031) if people on manual sensitivity hear background noise from a hidden tab.
 */
function isPageHidden(): boolean {
  return typeof document !== "undefined" && document.visibilityState === "hidden";
}

export type VoicePhase = "idle" | "connecting" | "connected" | "reconnecting";

/** A camera shown in your call view, and how large its tile is (ADR-0035). */
export interface WatchedCamera {
  readonly userId: Snowflake;
  readonly size: VideoTileSize;
}

/** Why voice stopped or could not start; shown in the voice panel until dismissed or retried. */
export type VoiceProblem =
  | { kind: "unsupported" }
  | { kind: "refused"; channelId: Snowflake; reason: VoiceJoinRefusal }
  | { kind: "disconnected"; channelId: Snowflake; reason: VoiceDisconnectReason }
  /** The instance never answered the offer. */
  | { kind: "no-answer"; channelId: Snowflake }
  /** Answered, but audio never flowed: usually the instance's UDP port is closed. */
  | { kind: "unreachable"; channelId: Snowflake }
  /** Connected, then lost, and the silent attempts did not bring it back. */
  | { kind: "connection-lost"; channelId: Snowflake };

export type VoiceCue =
  | "self-join"
  | "self-leave"
  | "peer-join"
  | "peer-leave"
  | "mute"
  | "unmute"
  | "deafen"
  | "undeafen"
  | "push-to-talk-press"
  | "push-to-talk-release";

/** One receive slot's voice, playing. */
export interface AudioOutput {
  /** 0 is silent, 1 as received, up to 4 (200 % of 200 %). */
  setGain(gain: number): void;
  /** `null`: the system's default output. Ignored where the browser cannot choose. */
  setOutputDevice(deviceId: string | null): void;
  stop(): void;
}

/** The microphone's loudness, from an `AnalyserNode` on a copy of its track. */
export interface LevelMeter {
  /** RMS of the latest samples, 0 to 1. */
  level(): number;
  stop(): void;
}

/** The microphone through a gain, for an input volume other than 100 %. */
export interface InputAmplifier {
  /** What is sent instead of the microphone's own track. */
  readonly track: MediaStreamTrack;
  setGain(gain: number): void;
  stop(): void;
}

export type { MicrophoneChoice } from "./voice-processing";

/** The microphone through the processing chain (ADR-0031): RNNoise, equaliser, compressor, limiter. */
export interface MicrophoneProcessor {
  /** What is metered, gated and sent instead of the microphone's own track. */
  readonly track: MediaStreamTrack;
  /** The sliders, live. */
  setEqualizer(equalizer: EqualizerDecibels): void;
  stop(): void;
}

/** A microphone as opened: the browser's stream, and the processing on it when any is on. */
interface OpenedMicrophone {
  readonly stream: MediaStream;
  readonly processor: MicrophoneProcessor | null;
}

function closeOpenedMicrophone(opened: OpenedMicrophone): void {
  opened.processor?.stop();
  opened.stream.getTracks().forEach((track) => track.stop());
}

/** What the session needs from the browser and the gateway; tests give fakes. */
export interface VoicePorts {
  /** Whether it left: false while the gateway is not connected. */
  sendFrame(frame: ClientFrame): boolean;
  /** `null` where the browser has no WebRTC. */
  createPeerConnection(): RTCPeerConnection | null;
  requestMicrophone(choice: MicrophoneChoice): Promise<MediaStream>;
  /** Loads RNNoise once; `null` when it is ready, else why it cannot run here. */
  prepareNoiseSuppressor(): Promise<NoiseSuppressorProblem | null>;
  /**
   * Builds the chain on `track`. `null` where the browser has no Web Audio (the track is sent as
   * it is); rejects when RNNoise, though prepared, cannot start. `onFailure`: RNNoise died later.
   */
  processMicrophone(
    track: MediaStreamTrack,
    processing: MicrophoneProcessing,
    onFailure: () => void,
  ): Promise<MicrophoneProcessor | null>;
  playTrack(track: MediaStreamTrack): AudioOutput;
  meterLevel(track: MediaStreamTrack): LevelMeter | null;
  /** `null` where the browser has no Web Audio: the microphone is then sent at 100 %. */
  amplify(track: MediaStreamTrack, gain: number): InputAmplifier | null;
  listDevices(): Promise<readonly AudioDevice[]>;
  /** The browser's screen picker (ADR-0037); rejects when cancelled or unavailable. */
  requestScreen(quality: ScreenShareQuality): Promise<MediaStream>;
  /** A camera at 720p (ADR-0035), the remembered one if plugged in; rejects when it cannot open. */
  requestCamera(deviceId: string | null): Promise<MediaStream>;
  /** The cameras the browser names (empty before one was allowed). */
  listCameras(): Promise<readonly CameraDevice[]>;
  /** An audio input sent as a shared screen's sound, untouched; rejects when it cannot open. */
  requestSoundSource(deviceId: string): Promise<MediaStream>;
  /**
   * Opus and VP8 to keep in offers with video, and H.264 on the receive slots where the browser
   * decodes it (ADR-0052); `null` where the browser cannot restrict codecs: audio only.
   */
  codecPreferences(): CodecPreferences | null;
  /** Calls `onChange` when a device is plugged or unplugged; returns how to stop. */
  watchDevices(onChange: () => void): () => void;
  storage(): Pick<Storage, "getItem" | "setItem"> | null;
}

export class VoiceSession {
  phase = $state<VoicePhase>("idle");
  /** The channel joined, or being joined. */
  channelId = $state<Snowflake | null>(null);
  /** When media first flowed in this channel, on the monotonic clock (`performance.now()`): the call's length counts from here. */
  joinedAt = $state<number | null>(null);
  problem = $state.raw<VoiceProblem | null>(null);
  /** Connected without a microphone: you hear, and show muted with this reason. */
  microphoneProblem = $state<MicrophoneProblem | null>(null);
  roundTripMilliseconds = $state<number | null>(null);
  toggles = $state.raw<VoiceToggles>(readVoiceToggles(null));
  /** From your own microphone's level, so the ring answers at once. */
  isSelfSpeaking = $state(false);
  /** From `ready`: false when the instance has no voice, so joining fails at once without asking for the microphone. */
  isVoiceEnabledOnInstance = $state(true);
  settings = $state.raw<VoiceSettings>(readVoiceSettings(null));
  /** Volume and local mute per person, for you only. */
  personSettings = $state.raw<ReadonlyMap<Snowflake, PersonVoiceSetting>>(new Map());
  /** The remembered microphone is unplugged: the default one is used meanwhile. */
  isInputDeviceMissing = $state(false);
  /** The remembered output is unplugged: the default one plays meanwhile. */
  isOutputDeviceMissing = $state(false);
  isMicrophoneTestRunning = $state(false);
  microphoneTestProblem = $state<MicrophoneProblem | null>(null);
  /** Why "advanced" noise suppression fell back to the browser's; forgotten when the choice changes. */
  noiseSuppressorProblem = $state<NoiseSuppressorProblem | null>(null);
  /** "S'écouter": the processed microphone plays back, from the settings page only. */
  isMonitoring = $state(false);
  /** Plays the join, leave and toggle sounds; set by the shell. */
  onCue: ((cue: VoiceCue) => void) | null = null;
  /** Your screen is shared in the call (ADR-0037). */
  isSharingScreen = $state(false);
  screenShareProblem = $state<ScreenShareProblem | null>(null);
  /** 720p, 1080p or 1440p, at 30 frames per second; remembered on this device. */
  screenShareQuality = $state<ScreenShareQuality>(DEFAULT_SCREEN_SHARE_QUALITY);
  /** The person whose shared screen you watch, if any. */
  watchedStreamUserId = $state<Snowflake | null>(null);
  /** The call view shows the channel's people and cameras in the sheet's place (ADR-0035); closed when the call ends. */
  isCallViewOpen = $state(false);
  /** The cameras you show and how large (`watchCameras`), the watched screen aside. */
  watchedCameras = $state.raw<readonly WatchedCamera[]>([]);
  /** The watched screen's and cameras' video tracks, by person, once their picture arrives. */
  videoTracks = $state.raw<ReadonlyMap<Snowflake, MediaStreamTrack>>(new Map());
  /** The video receive slots of this call take H.264 too (ADR-0052): this browser decodes it. */
  receivesH264 = $state(false);
  /** People whose picture the instance paused for this connection, too slow for it (`VOICE_VIDEO_PAUSED`). */
  pausedVideoUserIds = $state.raw<ReadonlySet<Snowflake>>(new Set());
  /** Whether the watched screen carries sound, sampled twice a second. */
  watchedStreamSound = $state<StreamSoundStatus>("listening");
  /** Each sharer's sound volume and mute, for you only, apart from their voice. */
  streamSoundSettings = $state.raw<ReadonlyMap<Snowflake, PersonVoiceSetting>>(new Map());
  /**
   * Where your share's sound comes from: `null` for the shared tab's, window's or screen's own (if
   * ticked in the browser's picker), else an audio input. Remembered on this device.
   */
  screenSoundDeviceId = $state<string | null>(null);
  /** The audio inputs that can be your share's sound, the system's sound first; listed on demand. */
  screenSoundDevices = $state.raw<readonly ScreenSoundDevice[]>([]);
  /** Said once in the panel about your share's sound, until dismissed or the share ends. */
  screenSoundNotice = $state<ScreenSoundNotice | null>(null);
  /** Your camera is on in the call (ADR-0035); it and your screen replace each other (ADR-0037). */
  isCameraOn = $state(false);
  /** Between the click and the camera's picture: the browser may be asking for the permission. */
  isCameraStarting = $state(false);
  cameraProblem = $state<CameraProblem | null>(null);
  /** Your camera's picture while it is on, for your own tile. */
  cameraTrack = $state.raw<MediaStreamTrack | null>(null);
  /** The settings' preview, opened only while your camera is off (else `cameraTrack` shows it). */
  cameraPreviewTrack = $state.raw<MediaStreamTrack | null>(null);
  cameraPreviewProblem = $state<CameraProblem | null>(null);
  /** The chosen camera, `null` for the browser's default; remembered on this device. */
  cameraDeviceId = $state<string | null>(null);
  /** The cameras the browser names, listed on demand. */
  cameraDevices = $state.raw<readonly CameraDevice[]>([]);
  /** What your share sends as sound now: the screen's own, the chosen input, or nothing; `null` while not sharing. */
  sharedSound = $state<"screen" | "input" | "none" | null>(null);

  private peer: RTCPeerConnection | null = null;
  private sender: RTCRtpSender | null = null;
  /** Sends your screen; `null` when the offer has no video. */
  private videoSender: RTCRtpSender | null = null;
  private videoReceivers: RTCRtpTransceiver[] = [];
  /** Sends your shared screen's sound (ADR-0037); `null` when the offer has no video. */
  private screenSoundSender: RTCRtpSender | null = null;
  /** Received video tracks, by the mid of their transceiver. */
  private videoTracksByMid = new Map<string, MediaStreamTrack>();
  /** Who each video receive slot carries now. */
  private videoSlotUserIds = new Map<string, Snowflake>();
  private screen: MediaStream | null = null;
  /** The audio input sent as your screen's sound, when one is chosen and open. */
  private screenSoundSource: MediaStream | null = null;
  /** Bumped by each change of your share's sound: a slower earlier one sees it is stale and frees its input. */
  private screenSoundSwitch = 0;
  /** The browser named its audio inputs: a remembered one missing from the list is unplugged, not hidden. */
  private areScreenSoundDevicesListed = false;
  /** The receive lines of watched screens' sound, after your own screen's sound line (ADR-0037). */
  private screenSoundReceivers: RTCRtpTransceiver[] = [];
  /** Reads the watched screen's sound level, from a copy of its track. */
  private streamSoundMeter: { track: MediaStreamTrack; meter: LevelMeter | null } | null = null;
  private streamPictureSince: number | null = null;
  /** The level rose on the current sound slot's track at least once. */
  private hasStreamSoundBeenHeard = false;
  private streamSoundTimer: ReturnType<typeof setInterval> | null = null;
  /** The browser's picker is open: a second click waits for it. */
  private isRequestingScreen = false;
  private camera: MediaStream | null = null;
  private cameraPreview: MediaStream | null = null;
  /** Bumped by each camera start, stop and switch: a slower earlier opening sees it is stale and frees its camera. */
  private cameraSwitch = 0;
  private cameraPreviewSwitch = 0;
  private isCameraPreviewStarting = false;
  /** Holds back a watch list sent too soon after the previous one; it then carries the newest. */
  private watchListTimer: ReturnType<typeof setTimeout> | null = null;
  private lastWatchListSentAt = Number.NEGATIVE_INFINITY;
  /** When the camera or screen was last turned on: an empty `VOICE_VIDEO_LAYERS` just after is the previous video's. */
  private videoStartedAt = Number.NEGATIVE_INFINITY;
  private microphone: MediaStream | null = null;
  /** Mirrors `microphone !== null` for the interface: the stream itself stays out of Svelte's proxies. */
  private hasMicrophone = $state(false);
  private processor: MicrophoneProcessor | null = null;
  private meter: LevelMeter | null = null;
  private amplifier: InputAmplifier | null = null;
  /** Bumped by each microphone switch: a slower earlier one sees it is stale. */
  private microphoneSwitch = 0;
  /** Bumped by each test start and stop: a slower earlier start sees it is stale and frees its stream. */
  private microphoneTestAttempt = 0;
  /** Each receive slot's voice, by the SDP mid of its transceiver. */
  private outputs: { mid: string | null; output: AudioOutput; track: MediaStreamTrack }[] = [];
  /** Who each receive slot carries now (`VOICE_SLOT_ASSIGNED`), for the current media session only. */
  private slotUserIds = new Map<string, Snowflake>();
  private isPushToTalkOpen = false;
  private lastAboveThresholdAt = Number.NEGATIVE_INFINITY;
  private stopWatchingDevices: (() => void) | null = null;
  private testMicrophone: MediaStream | null = null;
  private testProcessor: MicrophoneProcessor | null = null;
  private testMeter: LevelMeter | null = null;
  /** The track "S'écouter" plays, and where. */
  private monitor: { track: MediaStreamTrack; output: AudioOutput } | null = null;
  /** Bumped by each new offer and by stopping: older async steps see they are stale. */
  private negotiation = 0;
  private reconnectAttempts = 0;
  private hasConnectedOnce = false;
  private hasRetriedAfterMediaTimeout = false;
  private isAwaitingGateway = false;
  /** A `voice_state` could not leave (the gateway was down): sent again once it is back. */
  private hasUnsentVoiceState = false;
  private lastLoudAt = Number.NEGATIVE_INFINITY;
  private connectTimer: ReturnType<typeof setTimeout> | null = null;
  private iceGraceTimer: ReturnType<typeof setTimeout> | null = null;
  private ownStateDroppedTimer: ReturnType<typeof setTimeout> | null = null;
  private roundTripTimer: ReturnType<typeof setInterval> | null = null;
  private levelTimer: ReturnType<typeof setInterval> | null = null;
  private pushToTalkReleaseTimer: ReturnType<typeof setTimeout> | null = null;

  constructor(private readonly ports: VoicePorts) {
    const storage = ports.storage();
    this.toggles = readVoiceToggles(storage);
    this.settings = readVoiceSettings(storage);
    this.personSettings = readPersonVoiceSettings(storage);
    const quality = storage?.getItem(SCREEN_SHARE_QUALITY_STORAGE_KEY) ?? null;
    this.screenShareQuality = isScreenShareQuality(quality) ? quality : DEFAULT_SCREEN_SHARE_QUALITY;
    this.screenSoundDeviceId = readScreenSoundDeviceId(storage);
    this.streamSoundSettings = readPersonVoiceSettings(storage, STREAM_SOUND_SETTINGS_STORAGE_KEY);
    this.cameraDeviceId = readCameraDeviceId(storage);
  }

  /** Muted by choice, or connected with no microphone. */
  get isMicrophoneMuted(): boolean {
    return this.toggles.isMicrophoneMuted || (this.phase !== "idle" && !this.hasMicrophone);
  }

  /** Connected with a working microphone: the settings' meter reads it rather than opening another. */
  get isMicrophoneLive(): boolean {
    return this.phase !== "idle" && this.hasMicrophone;
  }

  /** From a click: the microphone permission is asked here, never on load. Joining another channel moves. */
  async join(channelId: Snowflake): Promise<void> {
    if (this.channelId === channelId && this.phase !== "idle") {
      return;
    }
    if (!this.isVoiceEnabledOnInstance) {
      this.problem = { kind: "refused", channelId, reason: "voice_unavailable" };
      return;
    }
    this.problem = null;
    // Video never follows you into another channel, as on Discord: its people did not see it start.
    this.releaseScreen();
    this.releaseCamera();
    this.watchedStreamUserId = null;
    this.watchedCameras = [];
    this.stopStreamSoundSampling();
    this.videoTracks = new Map();
    this.channelId = channelId;
    this.phase = "connecting";
    this.joinedAt = null;
    this.reconnectAttempts = 0;
    this.hasConnectedOnce = false;
    this.hasRetriedAfterMediaTimeout = false;
    this.clearOwnStateDroppedTimer();
    this.stopWatchingDevices ??= this.ports.watchDevices(() => void this.checkDevices());
    void this.checkDevices();
    if (this.microphone === null) {
      await this.acquireMicrophone();
      // Hung up, or joined elsewhere, while the browser asked.
      if (this.channelId !== channelId || !this.isActive()) {
        return;
      }
    }
    await this.negotiate();
  }

  leave(): void {
    if (this.phase === "idle") {
      return;
    }
    this.ports.sendFrame({ op: "voice_leave" });
    this.stop();
    this.onCue?.("self-leave");
  }

  /** Sign-out: the gateway closes too, so nothing is sent. */
  end(): void {
    this.stop();
    this.problem = null;
  }

  retry(): void {
    const problem = this.problem;
    if (problem !== null && "channelId" in problem) {
      void this.join(problem.channelId);
    }
  }

  dismissProblem(): void {
    this.problem = null;
  }

  async toggleMicrophone(): Promise<void> {
    const isMicrophoneMissing = this.isActive() && this.microphoneTrack() === undefined;
    // Shown muted only for want of a microphone: the click means "unmute", whatever the toggles say.
    const isOnlyMissing = isMicrophoneMissing && !this.toggles.isMicrophoneMuted;
    const next = isOnlyMissing ? this.toggles : toggleMicrophone(this.toggles);
    // Unmuting with no microphone asks for it again (this is a click), and stays muted if refused.
    if (!next.isMicrophoneMuted && isMicrophoneMissing) {
      await this.acquireMicrophone();
      const track = this.sentTrack();
      if (!track) {
        return;
      }
      await this.sender?.replaceTrack(track);
    }
    this.setToggles(next);
    this.onCue?.(next.isMicrophoneMuted ? "mute" : "unmute");
  }

  toggleDeafened(): void {
    const next = toggleDeafened(this.toggles);
    this.setToggles(next);
    this.onCue?.(next.isDeafened ? "deafen" : "undeafen");
  }

  // --- Settings ------------------------------------------------------------------------------

  /** Stores the settings and applies them at once, during a call too (no renegotiation). */
  updateSettings(next: VoiceSettings): void {
    const previous = this.settings;
    this.settings = next;
    writeVoiceSettings(this.ports.storage(), next);
    if (next.inputDeviceId !== previous.inputDeviceId) {
      this.isInputDeviceMissing = false;
    }
    if (next.noiseSuppression !== previous.noiseSuppression) {
      // Tried again on the next microphone: a failed load may have been a network hiccup.
      this.noiseSuppressorProblem = null;
    }
    if (isMicrophoneReopenNeeded(previous, next)) {
      void this.switchMicrophone();
      void this.restartMicrophoneTest();
    } else {
      if (next.equalizerDecibels !== previous.equalizerDecibels) {
        this.processor?.setEqualizer(next.equalizerDecibels);
        this.testProcessor?.setEqualizer(next.equalizerDecibels);
      }
      if (next.inputVolumePercent !== previous.inputVolumePercent && this.updateAmplifier()) {
        void this.sender?.replaceTrack(this.sentTrack() ?? null);
      }
    }
    if (next.inputMode !== previous.inputMode || next.pushToTalkKey?.code !== previous.pushToTalkKey?.code) {
      this.clearTimer("pushToTalkReleaseTimer");
      this.isPushToTalkOpen = false;
    }
    if (next.outputDeviceId !== previous.outputDeviceId) {
      this.isOutputDeviceMissing = false;
      this.applyOutputDevice();
      void this.checkDevices();
    }
    this.applyTransmission();
    this.applyGains();
    this.refreshMonitor();
  }

  /**
   * Someone this session starts with their sound off until the user turns them up: in a call, the
   * people the user blocked (ADR-0062). Set by the client. Only an overlay: it is never stored, so
   * the same person is heard as usual in a voice channel.
   */
  isMutedByDefault: ((userId: Snowflake) => boolean) | null = null;
  /** People muted by default whom the user turned up in this connection; forgotten when it ends. */
  private turnedUpUserIds = $state.raw<ReadonlySet<Snowflake>>(new Set());

  personSetting(userId: Snowflake): PersonVoiceSetting {
    const stored = this.storedPersonSetting(userId);
    return this.isMutedOnlyByDefault(userId) ? { ...stored, isLocallyMuted: true } : stored;
  }

  setPersonVolume(userId: Snowflake, volumePercent: number): void {
    this.setPersonSetting(userId, { ...this.storedPersonSetting(userId), volumePercent });
  }

  togglePersonMuted(userId: Snowflake): void {
    const stored = this.storedPersonSetting(userId);
    if (!stored.isLocallyMuted && this.isMutedByDefault?.(userId) === true) {
      // Turning a default mute up (or back down) lasts for this connection only.
      const turnedUp = new Set(this.turnedUpUserIds);
      if (!turnedUp.delete(userId)) {
        turnedUp.add(userId);
      }
      this.turnedUpUserIds = turnedUp;
      this.applyGains();
      return;
    }
    this.setPersonSetting(userId, { ...stored, isLocallyMuted: !stored.isLocallyMuted });
  }

  private storedPersonSetting(userId: Snowflake): PersonVoiceSetting {
    return this.personSettings.get(userId) ?? DEFAULT_PERSON_VOICE_SETTING;
  }

  private isMutedOnlyByDefault(userId: Snowflake): boolean {
    return this.isMutedByDefault?.(userId) === true && !this.turnedUpUserIds.has(userId);
  }

  /** The push-to-talk key went down (repeats included): the microphone opens while connected. */
  pressPushToTalk(): void {
    if (this.settings.inputMode !== "push-to-talk" || this.phase === "idle") {
      return;
    }
    this.clearTimer("pushToTalkReleaseTimer");
    if (this.isPushToTalkOpen) {
      return;
    }
    this.isPushToTalkOpen = true;
    this.applyTransmission();
    if (this.settings.arePushToTalkSoundsOn && !this.isMicrophoneMuted) {
      this.onCue?.("push-to-talk-press");
    }
  }

  /** The key came up, or the window lost focus with it held: closes after the release delay. */
  releasePushToTalk(): void {
    if (!this.isPushToTalkOpen || this.pushToTalkReleaseTimer !== null) {
      return;
    }
    if (this.settings.arePushToTalkSoundsOn && !this.isMicrophoneMuted) {
      this.onCue?.("push-to-talk-release");
    }
    const close = () => {
      this.pushToTalkReleaseTimer = null;
      this.isPushToTalkOpen = false;
      this.applyTransmission();
    };
    if (this.settings.pushToTalkReleaseDelayMilliseconds === 0) {
      close();
    } else {
      this.pushToTalkReleaseTimer = setTimeout(close, this.settings.pushToTalkReleaseDelayMilliseconds);
    }
  }

  /** Opens the microphone for the settings' meter, from a click; outside a call only. */
  async startMicrophoneTest(): Promise<void> {
    if (this.isMicrophoneTestRunning) {
      return;
    }
    this.isMicrophoneTestRunning = true;
    this.microphoneTestProblem = null;
    this.microphoneTestAttempt += 1;
    const attempt = this.microphoneTestAttempt;
    try {
      const opened = await this.openMicrophone();
      if (attempt !== this.microphoneTestAttempt || !this.isMicrophoneTestRunning) {
        closeOpenedMicrophone(opened);
        return;
      }
      this.testMicrophone = opened.stream;
      this.testProcessor = opened.processor;
      const track = this.testTrack();
      this.testMeter = track ? this.ports.meterLevel(track) : null;
      this.refreshMonitor();
    } catch (error) {
      if (attempt === this.microphoneTestAttempt) {
        this.microphoneTestProblem = microphoneProblemOf(error);
        this.isMicrophoneTestRunning = false;
      }
    }
  }

  /** Leaving the settings page stops the test, frees the microphone and stops listening to yourself. */
  stopMicrophoneTest(): void {
    this.isMonitoring = false;
    this.closeMicrophoneTest();
  }

  /**
   * "S'écouter": plays what others would hear, at your input volume and on your output. Outside a
   * call it starts the microphone test, since this is a click.
   */
  setMonitoring(isOn: boolean): void {
    this.isMonitoring = isOn;
    if (isOn && !this.isMicrophoneLive && !this.isMicrophoneTestRunning) {
      void this.startMicrophoneTest();
    }
    this.refreshMonitor();
  }

  /**
   * Loads RNNoise ahead of the first join (a voice channel or a call button pointed at, pressed or
   * focused, a call ringing, Voice settings opened, or the first minute gone by), so joining does
   * not wait for it. Nothing is remembered: a failure here is retried on joining.
   */
  preloadNoiseSuppressor(): void {
    if (this.settings.noiseSuppression === "advanced" && this.noiseSuppressorProblem === null) {
      void this.ports.prepareNoiseSuppressor();
    }
  }

  /**
   * Preloads RNNoise once the start is long over (`NOISE_SUPPRESSOR_PRELOAD_DELAY_MILLISECONDS`), if
   * the instance has voice then; returns the cancel.
   */
  preloadNoiseSuppressorAfterStart(): () => void {
    const timer = setTimeout(() => {
      if (this.isVoiceEnabledOnInstance) {
        this.preloadNoiseSuppressor();
      }
    }, NOISE_SUPPRESSOR_PRELOAD_DELAY_MILLISECONDS);
    return () => clearTimeout(timer);
  }

  /** Asks for the microphone only so the browser names the devices; nothing keeps listening. */
  async allowMicrophone(): Promise<MicrophoneProblem | null> {
    try {
      const stream = await this.ports.requestMicrophone(microphoneChoiceOf(this.settings, null, false));
      stream.getTracks().forEach((track) => track.stop());
      return null;
    } catch (error) {
      return microphoneProblemOf(error);
    }
  }

  /** The level the settings' meter shows, in dB after the input volume; `null` while nothing listens. */
  microphoneDecibels(): number | null {
    const meter = this.testMeter ?? (this.isMicrophoneLive ? this.meter : null);
    return meter === null ? null : decibelsOfLevel(meter.level() * this.inputGain());
  }

  // --- Signalling from the gateway -----------------------------------------------------------

  /**
   * The id of the latest offer: answers and refusals of older offers (sent before a reconnection or
   * a move) are ignored, since they do not match this peer connection.
   */
  get currentOfferId(): number {
    return this.negotiation;
  }

  async applyAnswer(channelId: Snowflake, offerId: number, sdpAnswer: string): Promise<void> {
    const peer = this.peer;
    if (
      channelId !== this.channelId ||
      offerId !== this.currentOfferId ||
      peer === null ||
      peer.signalingState !== "have-local-offer"
    ) {
      return;
    }
    const generation = this.negotiation;
    // A new media session: the slots' speakers of the old one mean nothing any more.
    this.slotUserIds.clear();
    this.applyGains();
    this.videoSlotUserIds.clear();
    // A picture starts as not paused in each media session.
    this.pausedVideoUserIds = new Set();
    try {
      await peer.setRemoteDescription({ type: "answer", sdp: sdpAnswer });
    } catch (error) {
      if (generation === this.negotiation) {
        console.warn("the instance's voice answer was refused", error);
        this.connectionFailed();
      }
      return;
    }
    // A join starts with the video off and forgets what you watched: say both again.
    if (this.screen !== null || this.camera !== null) {
      this.videoStartedAt = Date.now();
      this.sendVoiceState();
    }
    if (this.watchedStreamUserId !== null || this.watchedCameras.length > 0) {
      this.sendWatchList();
    }
  }

  refuse(channelId: Snowflake, offerId: number, reason: VoiceJoinRefusal): void {
    if (channelId !== this.channelId || offerId !== this.currentOfferId || this.phase === "idle") {
      return;
    }
    // A refused move may leave the old connection on the instance: it ends too.
    this.ports.sendFrame({ op: "voice_leave" });
    this.stop();
    this.problem = { kind: "refused", channelId, reason };
  }

  disconnectedByServer(channelId: Snowflake, reason: VoiceDisconnectReason): void {
    if (channelId !== this.channelId || this.phase === "idle") {
      return;
    }
    this.clearOwnStateDroppedTimer();
    if (reason === "media_timeout" && !this.hasRetriedAfterMediaTimeout) {
      this.hasRetriedAfterMediaTimeout = true;
      this.rejoin();
      return;
    }
    this.stop();
    this.problem = { kind: "disconnected", channelId, reason };
    this.onCue?.("self-leave");
  }

  /** The instance now relays `userId` on the receive slot whose transceiver has `mid`. */
  assignSlot(channelId: Snowflake, mid: string, userId: Snowflake): void {
    if (channelId !== this.channelId || this.phase === "idle") {
      return;
    }
    if (this.videoReceivers.some((transceiver) => transceiver.mid === mid)) {
      // A person has one video slot: the instance frees the old one without a word when it stops
      // relaying them, and may give it to someone else at once.
      for (const [otherMid, otherUserId] of this.videoSlotUserIds) {
        if (otherUserId === userId || otherMid === mid) {
          this.videoSlotUserIds.delete(otherMid);
        }
      }
      this.videoSlotUserIds.set(mid, userId);
      this.refreshVideoTracks();
      return;
    }
    this.slotUserIds.set(mid, userId);
    this.applyGains();
  }

  /** Whether this browser and this connection can share a screen now. */
  get canShareScreen(): boolean {
    return this.phase === "connected" && this.videoSender !== null;
  }

  /** From a click: opens the browser's screen picker, then shares what was chosen (ADR-0037). */
  async startScreenShare(): Promise<void> {
    if (!this.canShareScreen || this.screen !== null || this.isRequestingScreen) {
      return;
    }
    this.screenShareProblem = null;
    const channelId = this.channelId;
    let stream: MediaStream;
    this.isRequestingScreen = true;
    try {
      stream = await this.ports.requestScreen(this.screenShareQuality);
    } catch (error) {
      this.screenShareProblem = screenShareProblemOf(error);
      return;
    } finally {
      this.isRequestingScreen = false;
    }
    const track = stream.getVideoTracks()[0];
    // Hung up or moved while the picker was open: this stream would never be stopped. A
    // reconnection meanwhile is fine: the new connection's sender takes it.
    const sender = this.videoSender;
    if (track === undefined || sender === null || this.phase === "idle" || this.channelId !== channelId) {
      stream.getTracks().forEach((stopped) => stopped.stop());
      return;
    }
    track.contentHint = "detail";
    // The browser's own "Stop sharing" button.
    track.addEventListener("ended", () => this.stopScreenShare());
    // One video per person (ADR-0037): the screen takes the camera's place on the same sender.
    this.releaseCamera();
    this.screen = stream;
    this.isSharingScreen = true;
    this.videoStartedAt = Date.now();
    try {
      await sender.replaceTrack(track);
    } catch (error) {
      if (this.screen === stream) {
        console.warn("couldn't send the shared screen", error);
        this.stopScreenShare();
        this.screenShareProblem = "unsupported";
      }
      return;
    }
    // Stopped, hung up or moved during the swap: nothing to announce.
    if (this.screen !== stream) {
      return;
    }
    // The quality may have changed since this connection's encodings were set.
    this.applyScreenShareQualityToSender(sender);
    this.sendVoiceState();
    // The panel names the chosen input under the live line, and an unplugged one is not tried.
    await this.refreshScreenSoundDevices();
    await this.applyScreenSound(true);
  }

  /** Remembered for the next share, and applied at once to the current one. `null`: the screen's own sound. */
  setScreenSoundDevice(deviceId: string | null): void {
    this.rememberScreenSoundDevice(deviceId);
    if (this.screen !== null) {
      void this.applyScreenSound(false);
    }
  }

  /**
   * Lists the audio inputs that can be your share's sound, when its options open and when a share
   * starts; the microphone your voice uses is left out.
   */
  async refreshScreenSoundDevices(): Promise<void> {
    try {
      const devices = await this.ports.listDevices();
      const voiceInputDeviceId = this.isInputDeviceMissing ? null : this.settings.inputDeviceId;
      this.screenSoundDevices = screenSoundDevicesOf(devices, voiceInputDeviceId);
      this.areScreenSoundDevicesListed = devices.some((device) => device.kind === "audioinput" && device.label !== "");
    } catch (error) {
      console.warn("couldn't list the sound sources", error);
    }
  }

  /** Your share's sound is an input that is not system sound, while your microphone is muted: still heard. */
  get isMutedMicrophoneHeardInShare(): boolean {
    const source = this.screenSoundDevices.find((device) => device.deviceId === this.screenSoundDeviceId);
    return this.sharedSound === "input" && source !== undefined && !source.isSystemSound && this.isMicrophoneMuted;
  }

  dismissScreenSoundNotice(): void {
    this.screenSoundNotice = null;
  }

  stopScreenShare(): void {
    if (this.screen === null) {
      return;
    }
    this.releaseScreen();
    if (this.phase !== "idle") {
      void this.videoSender?.replaceTrack(null).catch(() => {});
      this.sendVoiceState();
    }
  }

  /** Remembered for the next share, and applied at once to the current one. */
  setScreenShareQuality(quality: ScreenShareQuality): void {
    this.screenShareQuality = quality;
    this.ports.storage()?.setItem(SCREEN_SHARE_QUALITY_STORAGE_KEY, quality);
    if (this.videoSender !== null && this.camera === null) {
      this.applyScreenShareQualityToSender(this.videoSender);
    }
    void this.screen
      ?.getVideoTracks()[0]
      ?.applyConstraints(screenCaptureConstraints(quality))
      .catch((error: unknown) => console.warn("couldn't change the shared screen's size", error));
  }

  private applyScreenShareQualityToSender(sender: RTCRtpSender): void {
    const parameters = sender.getParameters();
    parameters.encodings = withQuality(parameters.encodings, this.screenShareQuality);
    void sender.setParameters(parameters).catch((error: unknown) => console.warn("couldn't change the shared screen's bit rate", error));
  }

  dismissScreenShareProblem(): void {
    this.screenShareProblem = null;
  }

  /** Same as screen sharing: connected, with the video lines. */
  get canUseCamera(): boolean {
    return this.canShareScreen;
  }

  /** From a click: turns your camera on in the call, in place of your screen if you share one. */
  async startCamera(): Promise<void> {
    if (!this.canUseCamera || this.camera !== null) {
      return;
    }
    this.cameraProblem = null;
    const attempt = ++this.cameraSwitch;
    const channelId = this.channelId;
    this.isCameraStarting = true;
    let stream: MediaStream;
    try {
      stream = await this.ports.requestCamera(this.cameraDeviceId);
    } catch (error) {
      if (attempt === this.cameraSwitch) {
        this.cameraProblem = cameraProblemOf(error);
        this.isCameraStarting = false;
      }
      return;
    }
    const track = stream.getVideoTracks()[0];
    const sender = this.videoSender;
    // Stopped, hung up or moved while the camera opened: this stream would never be stopped.
    if (track === undefined || sender === null || attempt !== this.cameraSwitch || this.phase === "idle" || this.channelId !== channelId) {
      stream.getTracks().forEach((stopped) => stopped.stop());
      if (attempt === this.cameraSwitch) {
        this.isCameraStarting = false;
      }
      return;
    }
    if (this.screen !== null) {
      this.releaseScreen();
    }
    this.isCameraStarting = false;
    await this.sendCamera(stream, sender);
    if (this.camera === stream) {
      this.sendVoiceState();
      void this.refreshCameraDevices();
    }
  }

  stopCamera(): void {
    // Also cancels a camera still opening.
    const wasOn = this.camera !== null;
    this.releaseCamera();
    if (wasOn && this.phase !== "idle") {
      void this.videoSender?.replaceTrack(null).catch(() => {});
      this.sendVoiceState();
    }
  }

  dismissCameraProblem(): void {
    this.cameraProblem = null;
  }

  /** Remembered for the next time, and applied at once to the camera on and to the preview. */
  async setCameraDevice(deviceId: string | null): Promise<void> {
    this.cameraDeviceId = deviceId;
    // Empty reads back as the default.
    this.ports.storage()?.setItem(CAMERA_DEVICE_STORAGE_KEY, deviceId ?? "");
    // A preview or a camera still opening restarts on the new choice, as one already open does.
    if (this.cameraPreview !== null || this.isCameraPreviewStarting) {
      this.releaseCameraPreview();
      void this.startCameraPreview();
    }
    if (this.isCameraStarting) {
      this.releaseCamera();
      await this.startCamera();
      return;
    }
    if (this.camera === null) {
      return;
    }
    const attempt = ++this.cameraSwitch;
    let stream: MediaStream;
    try {
      stream = await this.ports.requestCamera(deviceId);
    } catch (error) {
      // The camera on stays as it was.
      if (attempt === this.cameraSwitch) {
        this.cameraProblem = cameraProblemOf(error);
      }
      return;
    }
    // Read after the wait: a reconnection meanwhile made a new sender.
    const sender = this.videoSender;
    if (attempt !== this.cameraSwitch || this.camera === null || sender === null) {
      stream.getTracks().forEach((stopped) => stopped.stop());
      return;
    }
    this.camera.getTracks().forEach((stopped) => stopped.stop());
    await this.sendCamera(stream, sender);
  }

  /** Lists the cameras when the settings or the camera's menu open. */
  async refreshCameraDevices(): Promise<void> {
    try {
      this.cameraDevices = await this.ports.listCameras();
    } catch (error) {
      console.warn("couldn't list the cameras", error);
    }
  }

  /** The settings' preview; while your camera is on, `cameraTrack` already shows it. */
  async startCameraPreview(): Promise<void> {
    if (this.cameraPreview !== null || this.isCameraPreviewStarting || this.camera !== null) {
      return;
    }
    this.cameraPreviewProblem = null;
    const attempt = ++this.cameraPreviewSwitch;
    this.isCameraPreviewStarting = true;
    let stream: MediaStream;
    try {
      stream = await this.ports.requestCamera(this.cameraDeviceId);
    } catch (error) {
      if (attempt === this.cameraPreviewSwitch) {
        this.isCameraPreviewStarting = false;
        this.cameraPreviewProblem = cameraProblemOf(error);
      }
      return;
    }
    if (attempt !== this.cameraPreviewSwitch) {
      stream.getTracks().forEach((stopped) => stopped.stop());
      return;
    }
    this.isCameraPreviewStarting = false;
    this.cameraPreview = stream;
    this.cameraPreviewTrack = stream.getVideoTracks()[0] ?? null;
    await this.refreshCameraDevices();
  }

  stopCameraPreview(): void {
    this.releaseCameraPreview();
    this.cameraPreviewProblem = null;
  }

  /**
   * Shows these cameras in your call view, replacing the previous list; the same list again sends
   * nothing, so a layout may call it on every change.
   */
  watchCameras(cameras: readonly WatchedCamera[]): void {
    const isSame =
      cameras.length === this.watchedCameras.length &&
      cameras.every((camera, index) => camera.userId === this.watchedCameras[index]?.userId && camera.size === this.watchedCameras[index]?.size);
    if (isSame) {
      return;
    }
    this.watchedCameras = [...cameras];
    this.refreshVideoTracks();
    if (this.phase !== "idle") {
      this.requestWatchListSend();
    }
  }

  /** Only during a call: there is nothing to show otherwise. */
  openCallView(): void {
    this.isCallViewOpen = this.phase !== "idle";
  }

  closeCallView(): void {
    this.isCallViewOpen = false;
  }

  /** Watches `userId`'s shared screen large, or nothing with `null`. */
  watchStream(userId: Snowflake | null): void {
    if (userId === this.watchedStreamUserId) {
      return;
    }
    this.watchedStreamUserId = userId;
    this.refreshVideoTracks();
    this.requestWatchListSend();
    this.stopStreamSoundSampling();
    if (userId !== null) {
      this.streamSoundTimer = setInterval(() => this.sampleStreamSound(), STREAM_SOUND_SAMPLE_INTERVAL_MILLISECONDS);
    }
  }

  streamSoundSetting(userId: Snowflake): PersonVoiceSetting {
    return this.streamSoundSettings.get(userId) ?? DEFAULT_PERSON_VOICE_SETTING;
  }

  setStreamVolume(userId: Snowflake, volumePercent: number): void {
    this.setStreamSoundSetting(userId, { ...this.streamSoundSetting(userId), volumePercent });
  }

  toggleStreamMuted(userId: Snowflake): void {
    const current = this.streamSoundSetting(userId);
    this.setStreamSoundSetting(userId, { ...current, isLocallyMuted: !current.isLocallyMuted });
  }

  /** The instance paused `userId`'s picture for this connection (too slow for it), or resumed it. */
  noteVideoPaused(channelId: Snowflake, userId: Snowflake, isPaused: boolean): void {
    if (channelId !== this.channelId || this.phase === "idle" || this.pausedVideoUserIds.has(userId) === isPaused) {
      return;
    }
    const next = new Set(this.pausedVideoUserIds);
    if (isPaused) {
      next.add(userId);
    } else {
      next.delete(userId);
    }
    this.pausedVideoUserIds = next;
  }

  /** The instance refused to relay your camera or screen. */
  refuseVideo(channelId: Snowflake, reason: VoiceVideoRefusal): void {
    if (channelId !== this.channelId) {
      return;
    }
    if (this.screen !== null) {
      this.releaseScreen();
      this.screenShareProblem = reason;
    } else if (this.camera !== null) {
      this.releaseCamera();
      this.cameraProblem = reason;
    } else {
      return;
    }
    void this.videoSender?.replaceTrack(null).catch(() => {});
  }

  /** The layers of your screen someone watches: the others are paused (ADR-0035). */
  applyVideoLayers(channelId: Snowflake, active: readonly SimulcastLayer[]): void {
    const sender = this.videoSender;
    if (channelId !== this.channelId || sender === null) {
      return;
    }
    if (active.length === 0) {
      // The instance stopped relaying your video (permission gone, or nothing sent for 10 s),
      // unless this is the end of a video stopped just before this one started.
      if (Date.now() - this.videoStartedAt <= VIDEO_RESTART_GRACE_MILLISECONDS) {
        return;
      }
      if (this.screen !== null) {
        this.releaseScreen();
        this.screenShareProblem = "stopped";
      } else if (this.camera !== null) {
        this.releaseCamera();
        this.cameraProblem = "stopped";
      } else {
        return;
      }
      void sender.replaceTrack(null).catch(() => {});
      return;
    }
    const parameters = sender.getParameters();
    parameters.encodings = withActiveLayers(parameters.encodings, active);
    void sender.setParameters(parameters).catch((error: unknown) => console.warn("couldn't pause unwatched layers", error));
  }

  /** The instance no longer lists you in the channel you are in: a fresh offer follows. */
  noteOwnStateDropped(channelId: Snowflake): void {
    if (channelId !== this.channelId || this.phase === "idle" || this.ownStateDroppedTimer !== null) {
      return;
    }
    this.ownStateDroppedTimer = setTimeout(() => {
      this.ownStateDroppedTimer = null;
      this.rejoin();
    }, OWN_STATE_DROPPED_GRACE_MILLISECONDS);
  }

  /** A new gateway session knows nothing of the old one's voice: offer again. */
  noteGatewayReady(): void {
    this.rejoin();
  }

  /** A resumed session kept its voice if audio still flows; otherwise offer again. */
  noteGatewayResumed(): void {
    if (this.isAwaitingGateway || !this.isMediaConnected()) {
      // The offer carries the current mute and deafen.
      this.rejoin();
    } else if (this.hasUnsentVoiceState) {
      this.sendVoiceState();
    }
  }

  /** The browser is back online: audio over the old network path will not come back. */
  noteBackOnline(): void {
    if (!this.isMediaConnected()) {
      this.rejoin();
    }
  }

  // --- Inside ----------------------------------------------------------------------------------

  /** Methods rather than inline reads: these change across awaits, which TypeScript's narrowing ignores. */
  private isActive(): boolean {
    return this.phase !== "idle";
  }

  /** The processed microphone when processing is on, else the browser's track. */
  private microphoneTrack(): MediaStreamTrack | undefined {
    return this.processor?.track ?? this.microphone?.getAudioTracks()[0];
  }

  private testTrack(): MediaStreamTrack | undefined {
    return this.testProcessor?.track ?? this.testMicrophone?.getAudioTracks()[0];
  }

  /** What the send transceiver carries: the amplified microphone, or the microphone itself at 100 %. */
  private sentTrack(): MediaStreamTrack | undefined {
    return this.amplifier?.track ?? this.microphoneTrack();
  }

  private inputGain(): number {
    return this.settings.inputVolumePercent / 100;
  }

  private outputDeviceId(): string | null {
    return this.isOutputDeviceMissing ? null : this.settings.outputDeviceId;
  }

  /**
   * The microphone with its processing. RNNoise that cannot start falls back to the browser's
   * noise suppression, which has to be asked of `getUserMedia`: the microphone is opened again.
   */
  private async openMicrophone(): Promise<OpenedMicrophone> {
    const isNoiseSuppressorUsable = await this.isNoiseSuppressorUsable();
    const stream = await this.requestChosenMicrophone(isNoiseSuppressorUsable);
    const track = stream.getAudioTracks()[0];
    const processing = microphoneProcessingOf(this.settings, isNoiseSuppressorUsable);
    if (!track || processingStagesOf(processing).length === 0) {
      return { stream, processor: null };
    }
    try {
      let processor: MicrophoneProcessor | null = null;
      processor = await this.ports.processMicrophone(track, processing, () => this.noiseSuppressorDied(processor));
      return { stream, processor };
    } catch (error) {
      if (!processing.isNoiseSuppressorOn) {
        console.warn("couldn't process the microphone, it is sent as it is", error);
        return { stream, processor: null };
      }
      console.warn("couldn't start the noise suppressor", error);
      stream.getTracks().forEach((stoppedTrack) => stoppedTrack.stop());
      this.noiseSuppressorProblem = noiseSuppressorProblemOf(error);
      return this.openMicrophone();
    }
  }

  /**
   * RNNoise died after starting (its worklet failed, or it gives only silence while the microphone
   * is heard): the browser's filter takes over, the same way as when it cannot start.
   */
  private noiseSuppressorDied(failed: MicrophoneProcessor | null): void {
    const isLive = failed !== null && failed === this.processor;
    const isTest = failed !== null && failed === this.testProcessor;
    if (!isLive && !isTest) {
      return;
    }
    console.warn("the noise suppressor stopped, the browser's filter takes over");
    this.noiseSuppressorProblem = "failed";
    if (isLive) {
      void this.switchMicrophone();
    }
    if (isTest) {
      void this.restartMicrophoneTest();
    }
  }

  /** Whether RNNoise is wanted and can run; loads it the first time, waiting a few seconds at most. */
  private async isNoiseSuppressorUsable(): Promise<boolean> {
    if (this.settings.noiseSuppression !== "advanced" || this.noiseSuppressorProblem !== null) {
      return false;
    }
    let timer: ReturnType<typeof setTimeout> | undefined;
    const timeout = new Promise<"timed-out">((resolve) => {
      timer = setTimeout(() => resolve("timed-out"), NOISE_SUPPRESSOR_LOAD_TIMEOUT_MILLISECONDS);
    });
    const problem = await Promise.race([this.ports.prepareNoiseSuppressor(), timeout]).finally(() => clearTimeout(timer));
    if (problem === "timed-out") {
      return false;
    }
    // The choice may have changed while it loaded: a later microphone asks again.
    if (this.settings.noiseSuppression === "advanced") {
      this.noiseSuppressorProblem = problem;
    }
    return problem === null;
  }

  /** The remembered microphone, or the default one when it is unplugged (said in the panel). */
  private async requestChosenMicrophone(isNoiseSuppressorUsable: boolean): Promise<MediaStream> {
    const { inputDeviceId } = this.settings;
    if (inputDeviceId !== null) {
      try {
        const stream = await this.ports.requestMicrophone(microphoneChoiceOf(this.settings, inputDeviceId, isNoiseSuppressorUsable));
        this.isInputDeviceMissing = false;
        return stream;
      } catch (error) {
        if (microphoneProblemOf(error) !== "missing") {
          throw error;
        }
        this.isInputDeviceMissing = true;
      }
    }
    return this.ports.requestMicrophone(microphoneChoiceOf(this.settings, null, isNoiseSuppressorUsable));
  }

  /** Takes `opened` as the microphone, with its meter and amplifier; the previous one stops. */
  private installMicrophone(opened: OpenedMicrophone): void {
    this.releaseMicrophone();
    const { stream } = opened;
    this.microphone = stream;
    this.processor = opened.processor;
    this.hasMicrophone = true;
    this.microphoneProblem = null;
    // Unplugged mid-call: the device's track ends (never the processed one), and the default microphone takes over.
    stream.getAudioTracks()[0]?.addEventListener("ended", () => {
      if (stream === this.microphone) {
        this.isInputDeviceMissing = this.settings.inputDeviceId !== null;
        void this.switchMicrophone();
      }
    });
    // A slider may have moved while the chain was being built.
    if (this.settings.isVoiceEnhancementOn) {
      this.processor?.setEqualizer(this.settings.equalizerDecibels);
    }
    const track = this.microphoneTrack();
    this.meter = track ? this.ports.meterLevel(track) : null;
    this.updateAmplifier();
    this.applyTransmission();
    this.refreshMonitor();
  }

  private releaseMicrophone(): void {
    this.meter?.stop();
    this.meter = null;
    this.amplifier?.stop();
    this.amplifier = null;
    this.processor?.stop();
    this.processor = null;
    this.microphone?.getTracks().forEach((track) => track.stop());
    this.microphone = null;
    this.hasMicrophone = false;
    this.refreshMonitor();
  }

  /**
   * Another device or processing, during a call: a new track replaces the sent one, without
   * renegotiating. Also brings back a microphone that was unplugged (`missing`) once one is there.
   * Others are told when this mutes or unmutes you, as a toggle would.
   */
  private async switchMicrophone(): Promise<void> {
    if (this.phase === "idle" || (this.microphone === null && this.microphoneProblem !== "missing")) {
      return;
    }
    this.microphoneSwitch += 1;
    const attempt = this.microphoneSwitch;
    const wasMuted = this.isMicrophoneMuted;
    let opened: OpenedMicrophone;
    try {
      opened = await this.openMicrophone();
    } catch (error) {
      if (attempt === this.microphoneSwitch && this.isActive()) {
        this.releaseMicrophone();
        this.microphoneProblem = microphoneProblemOf(error);
        await this.sender?.replaceTrack(null);
        this.sendVoiceStateIfMuteChanged(wasMuted);
      }
      return;
    }
    if (attempt !== this.microphoneSwitch || !this.isActive()) {
      closeOpenedMicrophone(opened);
      return;
    }
    this.installMicrophone(opened);
    await this.sender?.replaceTrack(this.sentTrack() ?? null);
    this.sendVoiceStateIfMuteChanged(wasMuted);
  }

  private sendVoiceStateIfMuteChanged(wasMuted: boolean): void {
    if (this.isActive() && this.isMicrophoneMuted !== wasMuted) {
      this.sendVoiceState();
    }
  }

  /** The amplifier follows the input volume; true when the sent track changed. */
  private updateAmplifier(): boolean {
    const gain = this.inputGain();
    if (gain === 1) {
      if (this.amplifier === null) {
        return false;
      }
      this.amplifier.stop();
      this.amplifier = null;
      return true;
    }
    if (this.amplifier !== null) {
      this.amplifier.setGain(gain);
      return false;
    }
    const track = this.microphoneTrack();
    this.amplifier = track ? this.ports.amplify(track, gain) : null;
    return this.amplifier !== null;
  }

  /** Another microphone or processing: the test reopens, and "S'écouter" follows it. */
  private async restartMicrophoneTest(): Promise<void> {
    if (this.isMicrophoneTestRunning) {
      this.closeMicrophoneTest();
      await this.startMicrophoneTest();
    }
  }

  private closeMicrophoneTest(): void {
    this.microphoneTestAttempt += 1;
    this.isMicrophoneTestRunning = false;
    this.testMeter?.stop();
    this.testMeter = null;
    this.testProcessor?.stop();
    this.testProcessor = null;
    this.testMicrophone?.getTracks().forEach((track) => track.stop());
    this.testMicrophone = null;
    this.refreshMonitor();
  }

  /**
   * The test's microphone first, as the settings' meter reads it, at the input volume. In a call,
   * what is sent: it already carries the input volume, push-to-talk and the gate, so you hear
   * exactly what the others hear.
   */
  private monitoredTrack(): { track: MediaStreamTrack; gain: number } | null {
    if (this.testMicrophone !== null) {
      const track = this.testTrack();
      return track ? { track, gain: this.inputGain() } : null;
    }
    const track = this.isMicrophoneLive ? this.sentTrack() : undefined;
    return track ? { track, gain: 1 } : null;
  }

  /** Plays the test's or the call's processed microphone while "S'écouter" is on; nothing otherwise. */
  private refreshMonitor(): void {
    const monitored = this.isMonitoring ? this.monitoredTrack() : null;
    if (this.monitor !== null && this.monitor.track !== monitored?.track) {
      this.monitor.output.stop();
      this.monitor = null;
    }
    if (monitored === null) {
      return;
    }
    this.monitor ??= { track: monitored.track, output: this.ports.playTrack(monitored.track) };
    this.monitor.output.setGain(monitored.gain);
    this.monitor.output.setOutputDevice(this.outputDeviceId());
  }

  /** A device came or went: the remembered ones are used again when back, the defaults while away. */
  private async checkDevices(): Promise<void> {
    let devices: readonly AudioDevice[];
    try {
      devices = await this.ports.listDevices();
    } catch (error) {
      console.warn("couldn't list the audio devices", error);
      return;
    }
    if (!this.isActive()) {
      return;
    }
    const isOutputMissing = !isRememberedDevicePresent(devices, "audiooutput", this.settings.outputDeviceId);
    if (isOutputMissing !== this.isOutputDeviceMissing) {
      this.isOutputDeviceMissing = isOutputMissing;
      this.applyOutputDevice();
    }
    const isUnpluggedMicrophoneBack =
      this.isInputDeviceMissing && isRememberedDevicePresent(devices, "audioinput", this.settings.inputDeviceId);
    // The only microphone was unplugged: any device change may be it coming back.
    const mayMicrophoneBeBack = this.microphone === null && this.microphoneProblem === "missing";
    if (isUnpluggedMicrophoneBack || mayMicrophoneBeBack) {
      await this.switchMicrophone();
    }
  }

  private isMediaConnected(): boolean {
    const state = this.peer?.iceConnectionState;
    return state === "connected" || state === "completed";
  }

  private async acquireMicrophone(): Promise<void> {
    try {
      const opened = await this.openMicrophone();
      // Hung up meanwhile, or a second click got a stream first: this one would never be stopped.
      if (this.phase === "idle" || this.microphone !== null) {
        closeOpenedMicrophone(opened);
        return;
      }
      this.installMicrophone(opened);
    } catch (error) {
      this.microphoneProblem = microphoneProblemOf(error);
    }
  }

  private rejoin(): void {
    if (this.phase === "idle") {
      return;
    }
    this.phase = this.hasConnectedOnce ? "reconnecting" : "connecting";
    void this.negotiate();
  }

  /** A fresh peer connection and offer for the current channel; the server swaps the media session. */
  private async negotiate(): Promise<void> {
    const channelId = this.channelId;
    if (channelId === null) {
      return;
    }
    this.negotiation += 1;
    const generation = this.negotiation;
    this.closePeer();
    const peer = this.ports.createPeerConnection();
    if (peer === null) {
      this.stop();
      this.problem = { kind: "unsupported" };
      return;
    }
    this.peer = peer;
    const track = this.sentTrack() ?? null;
    const voice = peer.addTransceiver(track ?? "audio", { direction: "sendonly" });
    this.sender = voice.sender;
    this.slotUserIds.clear();
    const audioTransceivers = [voice];
    for (let slot = 0; slot < VOICE_RECEIVE_SLOTS; slot += 1) {
      audioTransceivers.push(peer.addTransceiver("audio", { direction: "recvonly" }));
    }
    this.addVideoTransceivers(peer, audioTransceivers);
    peer.addEventListener("track", (event) => {
      if (generation !== this.negotiation) {
        return;
      }
      if (event.track.kind === "video") {
        if (event.transceiver.mid !== null) {
          this.videoTracksByMid.set(event.transceiver.mid, event.track);
          this.refreshVideoTracks();
        }
        return;
      }
      const output = this.ports.playTrack(event.track);
      const mid = event.transceiver.mid;
      output.setOutputDevice(this.outputDeviceId());
      output.setGain(this.gainOfSlot(mid));
      this.outputs.push({ mid, output, track: event.track });
    });
    peer.addEventListener("iceconnectionstatechange", () => this.iceStateChanged(peer));
    this.applyTransmission();
    this.applyGains();
    try {
      await peer.setLocalDescription(await peer.createOffer());
      await waitForIceGathering(peer, ICE_GATHERING_TIMEOUT_MILLISECONDS);
    } catch (error) {
      if (generation === this.negotiation) {
        console.warn("couldn't prepare the voice offer", error);
        this.connectionFailed();
      }
      return;
    }
    const offer = peer.localDescription?.sdp;
    if (generation !== this.negotiation || offer === undefined) {
      return;
    }
    const isSent = this.ports.sendFrame({
      op: "voice_join",
      d: {
        channel_id: channelId,
        offer_id: generation,
        sdp_offer: offer,
        self_mute: this.isMicrophoneMuted,
        self_deaf: this.toggles.isDeafened,
      },
    });
    // The gateway is down: the next `ready` or `resumed` offers again.
    this.isAwaitingGateway = !isSent;
    if (isSent) {
      this.hasUnsentVoiceState = false;
    }
    if (isSent) {
      this.clearTimer("connectTimer");
      this.connectTimer = setTimeout(() => {
        this.connectTimer = null;
        this.connectionFailed();
      }, MEDIA_CONNECT_TIMEOUT_MILLISECONDS);
    }
  }

  private iceStateChanged(peer: RTCPeerConnection): void {
    if (peer !== this.peer) {
      return;
    }
    switch (peer.iceConnectionState) {
      case "connected":
      case "completed":
        this.clearTimer("iceGraceTimer");
        this.mediaConnected();
        return;
      case "disconnected":
        this.iceGraceTimer ??= setTimeout(() => {
          this.iceGraceTimer = null;
          this.connectionFailed();
        }, ICE_DISCONNECTED_GRACE_MILLISECONDS);
        return;
      case "failed":
        this.clearTimer("iceGraceTimer");
        this.connectionFailed();
        return;
      default:
        return;
    }
  }

  private mediaConnected(): void {
    this.clearTimer("connectTimer");
    if (this.phase === "connected" || this.phase === "idle") {
      return;
    }
    this.phase = "connected";
    this.reconnectAttempts = 0;
    // Audio flows again: a later media timeout deserves its own silent retry.
    this.hasRetriedAfterMediaTimeout = false;
    if (!this.hasConnectedOnce) {
      this.hasConnectedOnce = true;
      this.joinedAt = performance.now();
      this.onCue?.("self-join");
    }
    this.startSampling();
  }

  /** No answer, no audio, or audio lost: a few silent attempts, then the panel says so. */
  private connectionFailed(): void {
    const channelId = this.channelId;
    if (this.phase === "idle" || channelId === null) {
      return;
    }
    this.clearTimer("connectTimer");
    const hasAnswer = this.peer?.signalingState === "stable";
    // A first join that fails is not retried in silence: the reason is usually lasting.
    if (!this.hasConnectedOnce || this.reconnectAttempts >= MAXIMUM_RECONNECT_ATTEMPTS) {
      this.ports.sendFrame({ op: "voice_leave" });
      const wasConnected = this.hasConnectedOnce;
      this.stop();
      this.problem = wasConnected
        ? { kind: "connection-lost", channelId }
        : { kind: hasAnswer ? "unreachable" : "no-answer", channelId };
      return;
    }
    this.reconnectAttempts += 1;
    this.rejoin();
  }

  private setToggles(toggles: VoiceToggles): void {
    this.toggles = toggles;
    writeVoiceToggles(this.ports.storage(), toggles);
    this.applyTransmission();
    this.applyGains();
    if (this.phase !== "idle") {
      this.sendVoiceState();
    }
  }

  private sendVoiceState(): void {
    this.hasUnsentVoiceState = !this.ports.sendFrame({
      op: "voice_state",
      // Absent means off, as from clients without video.
      d: {
        self_mute: this.isMicrophoneMuted,
        self_deaf: this.toggles.isDeafened,
        ...(this.screen === null ? {} : { self_stream: true }),
        ...(this.camera === null ? {} : { self_video: true }),
      },
    });
  }

  /** Whether this call can show a picture in `codec`, as a voice state names it (absent: VP8). */
  canShowVideoIn(codec: VideoCodec | null | undefined): boolean {
    return codec === undefined || codec === null || codec === "vp8" || (codec === "h264" && this.receivesH264);
  }

  /**
   * The camera line (your camera or screen) with VP8 only, and the video receive slots with VP8
   * and, where the browser decodes it, H.264 Constrained Baseline (ADR-0052), so the offer stays
   * under the instance's limit (ADR-0035). Without codec choice, the offer stays audio only.
   */
  private addVideoTransceivers(peer: RTCPeerConnection, audioTransceivers: readonly RTCRtpTransceiver[]): void {
    this.receivesH264 = false;
    this.videoSender = null;
    this.screenSoundSender = null;
    this.videoReceivers = [];
    this.screenSoundReceivers = [];
    this.videoTracksByMid.clear();
    this.videoSlotUserIds.clear();
    const codecs = this.ports.codecPreferences();
    if (codecs === null) {
      return;
    }
    try {
      audioTransceivers.forEach((transceiver) => transceiver.setCodecPreferences(codecs.audio));
      const camera = peer.addTransceiver(this.sentVideoTrack() ?? "video", {
        direction: "sendonly",
        sendEncodings: this.camera === null ? screenEncodings(this.screenShareQuality) : cameraEncodings(),
      });
      camera.setCodecPreferences(codecs.video);
      const receivers: RTCRtpTransceiver[] = [];
      for (let slot = 0; slot < VIDEO_RECEIVE_SLOTS; slot += 1) {
        const receiver = peer.addTransceiver("video", { direction: "recvonly" });
        receiver.setCodecPreferences(codecs.receivedVideo);
        receivers.push(receiver);
      }
      // The shared screen's sound, then the watched screens' sound: audio lines after the video
      // ones, so the instance tells them from voices by their place (ADR-0037).
      const screenSound = peer.addTransceiver(this.sentScreenSound() ?? "audio", { direction: "sendonly" });
      screenSound.setCodecPreferences(codecs.audio);
      const soundReceivers: RTCRtpTransceiver[] = [];
      for (let slot = 0; slot < SCREEN_SOUND_RECEIVE_SLOTS; slot += 1) {
        const soundReceiver = peer.addTransceiver("audio", { direction: "recvonly" });
        soundReceiver.setCodecPreferences(codecs.audio);
        soundReceivers.push(soundReceiver);
      }
      this.videoSender = camera.sender;
      this.screenSoundSender = screenSound.sender;
      this.videoReceivers = receivers;
      this.screenSoundReceivers = soundReceivers;
      this.receivesH264 = codecs.receivesH264;
    } catch (error) {
      // A browser refusing simulcast or these codecs joins with audio only.
      console.warn("couldn't add video to the call", error);
    }
  }

  private requestWatchListSend(): void {
    if (this.watchListTimer !== null) {
      return;
    }
    const wait = this.lastWatchListSentAt + WATCH_LIST_MINIMUM_INTERVAL_MILLISECONDS - Date.now();
    if (wait <= 0) {
      this.sendWatchList();
      return;
    }
    this.watchListTimer = setTimeout(() => {
      this.watchListTimer = null;
      if (this.phase !== "idle") {
        this.sendWatchList();
      }
    }, wait);
  }

  /** The watched screen large first, then the cameras shown, 9 at most (ADR-0035). */
  private sendWatchList(): void {
    this.clearTimer("watchListTimer");
    this.lastWatchListSentAt = Date.now();
    const streamUserId = this.watchedStreamUserId;
    const watched = [
      ...(streamUserId === null ? [] : [{ userId: streamUserId, size: "large" as const }]),
      ...this.watchedCameras.filter((camera) => camera.userId !== streamUserId),
    ].slice(0, VIDEO_RECEIVE_SLOTS);
    this.ports.sendFrame({
      op: "voice_video_watch",
      d: { cameras: watched.map((camera) => ({ user_id: camera.userId, size: camera.size })) },
    });
  }

  private refreshVideoTracks(): void {
    const tracks = new Map<Snowflake, MediaStreamTrack>();
    for (const [mid, userId] of this.videoSlotUserIds) {
      const track = this.videoTracksByMid.get(mid);
      if (track !== undefined && this.isWatching(userId)) {
        tracks.set(userId, track);
      }
    }
    this.videoTracks = tracks;
  }

  private isWatching(userId: Snowflake): boolean {
    return userId === this.watchedStreamUserId || this.watchedCameras.some((camera) => camera.userId === userId);
  }

  private sentVideoTrack(): MediaStreamTrack | null {
    return (this.screen ?? this.camera)?.getVideoTracks()[0] ?? null;
  }

  /** Puts `stream` on the video sender at the camera's bit rates; on failure the camera turns off. */
  private async sendCamera(stream: MediaStream, sender: RTCRtpSender): Promise<void> {
    const track = stream.getVideoTracks()[0];
    if (track === undefined) {
      return;
    }
    track.contentHint = "motion";
    // Unplugged, or taken by the system.
    track.addEventListener("ended", () => {
      if (this.camera === stream) {
        this.stopCamera();
        this.cameraProblem = "ended";
      }
    });
    this.camera = stream;
    this.cameraTrack = track;
    this.isCameraOn = true;
    this.videoStartedAt = Date.now();
    try {
      await sender.replaceTrack(track);
    } catch (error) {
      if (this.camera === stream) {
        console.warn("couldn't send the camera", error);
        this.stopCamera();
        this.cameraProblem = "unsupported";
      }
      return;
    }
    if (this.camera !== stream) {
      return;
    }
    const parameters = sender.getParameters();
    parameters.encodings = withTargetsOf(parameters.encodings, cameraEncodings());
    void sender.setParameters(parameters).catch((error: unknown) => console.warn("couldn't set the camera's bit rate", error));
  }

  private releaseCamera(): void {
    this.cameraSwitch += 1;
    this.isCameraStarting = false;
    this.camera?.getTracks().forEach((track) => track.stop());
    this.camera = null;
    this.cameraTrack = null;
    this.isCameraOn = false;
  }

  private releaseCameraPreview(): void {
    this.cameraPreviewSwitch += 1;
    this.isCameraPreviewStarting = false;
    this.cameraPreview?.getTracks().forEach((track) => track.stop());
    this.cameraPreview = null;
    this.cameraPreviewTrack = null;
  }

  private releaseScreen(): void {
    this.screen?.getTracks().forEach((track) => track.stop());
    this.screen = null;
    this.isSharingScreen = false;
    this.screenSoundSwitch += 1;
    this.releaseScreenSoundSource();
    this.screenSoundNotice = null;
    this.sharedSound = null;
    void this.screenSoundSender?.replaceTrack(null).catch(() => {});
  }

  private releaseScreenSoundSource(): void {
    this.screenSoundSource?.getTracks().forEach((track) => track.stop());
    this.screenSoundSource = null;
  }

  /** The chosen audio input when open, else the sound the browser's picker gave with the screen, if any. */
  private sentScreenSound(): MediaStreamTrack | null {
    return this.screenSoundSource?.getAudioTracks()[0] ?? this.screen?.getAudioTracks()[0] ?? null;
  }

  /**
   * Opens the chosen audio input (if any) and sends it as the screen's sound, or the screen's own
   * sound when none is chosen or it cannot open. The screen's own track stays captured either way,
   * so going back to it needs no new picker. Says once, at the share's start, when nothing goes.
   */
  private async applyScreenSound(isShareStart: boolean): Promise<void> {
    const screen = this.screen;
    if (screen === null) {
      return;
    }
    this.screenSoundSwitch += 1;
    const attempt = this.screenSoundSwitch;
    let deviceId = this.screenSoundDeviceId;
    // Unplugged since it was chosen (or now your voice's microphone): the picker's sound instead,
    // without a warning at every share, and the choice is forgotten.
    const isUnlisted =
      deviceId !== null && this.areScreenSoundDevicesListed && !this.screenSoundDevices.some((device) => device.deviceId === deviceId);
    if (isShareStart && isUnlisted) {
      this.rememberScreenSoundDevice(null);
      deviceId = null;
    }
    let source: MediaStream | null = null;
    let isSourceUnavailable = false;
    if (deviceId !== null) {
      try {
        source = await this.ports.requestSoundSource(deviceId);
      } catch (error) {
        console.warn("couldn't open the chosen sound source for the shared screen", error);
        isSourceUnavailable = true;
      }
    }
    // Another choice, or the share's end, came meanwhile: this input would never be stopped.
    if (attempt !== this.screenSoundSwitch || this.screen !== screen) {
      source?.getTracks().forEach((track) => track.stop());
      return;
    }
    this.releaseScreenSoundSource();
    this.screenSoundSource = source;
    // Unplugged during the share: back to the screen's own sound, and said.
    source?.getAudioTracks()[0]?.addEventListener("ended", () => {
      if (this.screenSoundSource === source) {
        void this.applyScreenSound(false);
      }
    });
    const track = this.sentScreenSound();
    this.sharedSound = source !== null ? "input" : track !== null ? "screen" : "none";
    if (isSourceUnavailable) {
      this.screenSoundNotice = "source-unavailable";
    } else if (track !== null) {
      this.screenSoundNotice = null;
    } else if (isShareStart) {
      this.screenSoundNotice = "no-sound";
    }
    try {
      await this.screenSoundSender?.replaceTrack(track);
    } catch (error) {
      console.warn("couldn't send the shared screen's sound", error);
      if (attempt !== this.screenSoundSwitch || this.screen !== screen) {
        return;
      }
      // Nothing goes out: the panel must not claim the input, nor keep it open.
      if (source !== null) {
        this.releaseScreenSoundSource();
        this.screenSoundNotice = "source-unavailable";
      }
      this.sharedSound = "none";
    }
  }

  private rememberScreenSoundDevice(deviceId: string | null): void {
    this.screenSoundDeviceId = deviceId;
    try {
      this.ports.storage()?.setItem(SCREEN_SOUND_DEVICE_STORAGE_KEY, deviceId ?? "");
    } catch (error) {
      console.warn("couldn't remember the share's sound", error);
    }
  }

  private setStreamSoundSetting(userId: Snowflake, setting: PersonVoiceSetting): void {
    const next = new Map(this.streamSoundSettings);
    next.set(userId, setting);
    this.streamSoundSettings = next;
    writePersonVoiceSettings(this.ports.storage(), next, STREAM_SOUND_SETTINGS_STORAGE_KEY);
    this.applyGains();
  }

  private isScreenSoundSlot(mid: string): boolean {
    return this.screenSoundReceivers.some((transceiver) => transceiver.mid === mid);
  }

  /** The watched sharer's screen sound, once the instance put it on a slot (at its first packet). */
  private streamSoundTrackOf(userId: Snowflake): MediaStreamTrack | undefined {
    return this.outputs.find(({ mid }) => mid !== null && this.isScreenSoundSlot(mid) && this.slotUserIds.get(mid) === userId)?.track;
  }

  /**
   * Whether the watched screen has sound (`streamSoundStatus`): a sound slot for the sharer, and
   * one look at its level every 500 ms on a copy of its track (so your own volume and mute do not
   * change the answer) to confirm it. Deafened, the instance relays no sound to you, so the
   * picture counts as not shown and the wait starts again when you hear again.
   */
  private sampleStreamSound(): void {
    const userId = this.watchedStreamUserId;
    if (userId === null) {
      return;
    }
    const now = Date.now();
    const isPictureShown = this.videoTracks.has(userId) && !this.pausedVideoUserIds.has(userId) && !this.toggles.isDeafened;
    this.streamPictureSince = isPictureShown ? (this.streamPictureSince ?? now) : null;
    const track = this.streamSoundTrackOf(userId);
    if (this.streamSoundMeter?.track !== track) {
      this.streamSoundMeter?.meter?.stop();
      this.streamSoundMeter = track === undefined ? null : { track, meter: this.ports.meterLevel(track) };
      this.hasStreamSoundBeenHeard = false;
    }
    if ((this.streamSoundMeter?.meter?.level() ?? 0) >= STREAM_SOUND_LEVEL_THRESHOLD) {
      this.hasStreamSoundBeenHeard = true;
    }
    const status = streamSoundStatus(this.streamPictureSince, track !== undefined, this.hasStreamSoundBeenHeard, now);
    if (status !== this.watchedStreamSound) {
      this.watchedStreamSound = status;
    }
  }

  private stopStreamSoundSampling(): void {
    this.clearTimer("streamSoundTimer");
    this.streamSoundMeter?.meter?.stop();
    this.streamSoundMeter = null;
    this.streamPictureSince = null;
    this.hasStreamSoundBeenHeard = false;
    this.watchedStreamSound = "listening";
  }

  /** Whether the input mode lets sound out now (mute aside). */
  private isTransmitting(): boolean {
    if (this.settings.inputMode === "push-to-talk") {
      return this.isPushToTalkOpen;
    }
    return (
      this.settings.isSensitivityAutomatic ||
      isPageHidden() ||
      Date.now() - this.lastAboveThresholdAt < SENSITIVITY_GATE_HOLD_MILLISECONDS
    );
  }

  /**
   * Muting, push-to-talk and the sensitivity gate stop sending at once; the server's `SPEAK` check
   * is the enforcement, not this. The meter reads its own copy of the track, so the gate can reopen.
   */
  private applyTransmission(): void {
    const isMuted = this.toggles.isMicrophoneMuted;
    const isOpen = !isMuted && this.isTransmitting();
    const track = this.microphoneTrack();
    if (track) {
      track.enabled = !isMuted && (this.amplifier !== null || isOpen);
    }
    if (this.amplifier) {
      this.amplifier.track.enabled = isOpen;
    }
    if (this.processor) {
      // The device's track feeds the chain, so a closed gate or push-to-talk leaves it on for the
      // meter; muted (or deafened), it goes off too, so the browser's microphone indicator does.
      this.microphone?.getAudioTracks().forEach((deviceTrack) => (deviceTrack.enabled = !isMuted));
    }
  }

  private setPersonSetting(userId: Snowflake, setting: PersonVoiceSetting): void {
    const next = new Map(this.personSettings);
    next.set(userId, setting);
    this.personSettings = next;
    writePersonVoiceSettings(this.ports.storage(), next);
    this.applyGains();
  }

  private gainOfSlot(mid: string | null): number {
    const userId = mid === null ? undefined : this.slotUserIds.get(mid);
    if (mid !== null && this.isScreenSoundSlot(mid)) {
      const stream = userId === undefined ? null : this.streamSoundSetting(userId);
      return playbackGain(this.settings.outputVolumePercent, stream, this.toggles.isDeafened);
    }
    const person = userId === undefined ? null : this.personSetting(userId);
    return playbackGain(this.settings.outputVolumePercent, person, this.toggles.isDeafened);
  }

  /**
   * Output volume, each person's volume and local mute, and deafen (which wins). Public for the
   * client: who is muted by default changes with blocks and with who is in the call.
   */
  applyGains(): void {
    for (const { mid, output } of this.outputs) {
      output.setGain(this.gainOfSlot(mid));
    }
  }

  private applyOutputDevice(): void {
    const deviceId = this.outputDeviceId();
    for (const { output } of this.outputs) {
      output.setOutputDevice(deviceId);
    }
  }

  private startSampling(): void {
    this.roundTripTimer ??= setInterval(() => void this.sampleRoundTrip(), ROUND_TRIP_SAMPLE_INTERVAL_MILLISECONDS);
    this.levelTimer ??= setInterval(() => this.sampleLevel(), LEVEL_SAMPLE_INTERVAL_MILLISECONDS);
    void this.sampleRoundTrip();
  }

  private async sampleRoundTrip(): Promise<void> {
    const peer = this.peer;
    if (peer === null) {
      return;
    }
    try {
      const report = await peer.getStats();
      if (peer === this.peer) {
        this.roundTripMilliseconds = roundTripMillisecondsOf(report.values()) ?? this.roundTripMilliseconds;
      }
    } catch (error) {
      console.warn("couldn't read the voice statistics", error);
    }
  }

  private sampleLevel(): void {
    const now = Date.now();
    const level = this.isMicrophoneMuted ? 0 : (this.meter?.level() ?? 0) * this.inputGain();
    if (level >= SPEAKING_LEVEL_THRESHOLD) {
      this.lastLoudAt = now;
    }
    if (decibelsOfLevel(level) >= this.settings.sensitivityThresholdDecibels && level > 0) {
      this.lastAboveThresholdAt = now;
    }
    this.applyTransmission();
    const isManualGate = this.settings.inputMode === "voice-activity" && !this.settings.isSensitivityAutomatic;
    // Your ring follows what leaves: the gate itself when manual, else being heard and loud.
    const isHeard = !this.isMicrophoneMuted && this.isTransmitting();
    const isSpeaking =
      this.phase === "connected" && isHeard && (isManualGate || now - this.lastLoudAt < SPEAKING_HOLD_MILLISECONDS);
    if (isSpeaking !== this.isSelfSpeaking) {
      this.isSelfSpeaking = isSpeaking;
    }
  }

  private closePeer(): void {
    this.clearTimer("connectTimer");
    this.clearTimer("iceGraceTimer");
    this.peer?.close();
    this.peer = null;
    this.sender = null;
    for (const { output } of this.outputs) {
      output.stop();
    }
    this.outputs = [];
    this.slotUserIds.clear();
    this.videoSender = null;
    this.screenSoundSender = null;
    this.videoReceivers = [];
    this.screenSoundReceivers = [];
    this.videoTracksByMid.clear();
    this.videoSlotUserIds.clear();
    this.videoTracks = new Map();
  }

  /** Everything local ends; the toggles stay, as on Discord. */
  private stop(): void {
    this.negotiation += 1;
    this.closePeer();
    this.clearOwnStateDroppedTimer();
    this.clearTimer("roundTripTimer");
    this.clearTimer("levelTimer");
    this.clearTimer("pushToTalkReleaseTimer");
    this.clearTimer("watchListTimer");
    this.microphoneSwitch += 1;
    // Listening to the call's microphone ends with it; the settings' test keeps its own.
    if (!this.isMicrophoneTestRunning) {
      this.isMonitoring = false;
    }
    this.releaseMicrophone();
    this.releaseScreen();
    this.releaseCamera();
    this.watchedStreamUserId = null;
    this.watchedCameras = [];
    this.isCallViewOpen = false;
    this.turnedUpUserIds = new Set();
    this.stopStreamSoundSampling();
    this.pausedVideoUserIds = new Set();
    this.stopWatchingDevices?.();
    this.stopWatchingDevices = null;
    this.microphoneProblem = null;
    this.isInputDeviceMissing = false;
    this.isOutputDeviceMissing = false;
    this.isPushToTalkOpen = false;
    this.lastAboveThresholdAt = Number.NEGATIVE_INFINITY;
    this.isAwaitingGateway = false;
    this.hasUnsentVoiceState = false;
    this.isSelfSpeaking = false;
    this.lastLoudAt = Number.NEGATIVE_INFINITY;
    this.roundTripMilliseconds = null;
    this.channelId = null;
    this.joinedAt = null;
    this.phase = "idle";
  }

  private clearOwnStateDroppedTimer(): void {
    this.clearTimer("ownStateDroppedTimer");
  }

  private clearTimer(
    name:
      | "connectTimer"
      | "iceGraceTimer"
      | "ownStateDroppedTimer"
      | "roundTripTimer"
      | "levelTimer"
      | "pushToTalkReleaseTimer"
      | "streamSoundTimer"
      | "watchListTimer",
  ): void {
    const timer = this[name];
    if (timer !== null) {
      clearTimeout(timer);
      clearInterval(timer);
      this[name] = null;
    }
  }
}
