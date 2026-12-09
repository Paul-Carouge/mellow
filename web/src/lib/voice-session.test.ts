import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { type ClientFrame, SCREEN_SOUND_RECEIVE_SLOTS, type VideoCodec, VIDEO_RECEIVE_SLOTS, VOICE_RECEIVE_SLOTS } from "./protocol";
import type { EqualizerDecibels } from "./voice-settings";
import type { MicrophoneProcessing, NoiseSuppressorProblem } from "./voice-processing";
import { type AudioDevice, DEFAULT_VOICE_SETTINGS, PERSON_VOICE_SETTINGS_STORAGE_KEY, VOICE_SETTINGS_STORAGE_KEY } from "./voice-settings";
import { type MicrophoneChoice, NOISE_SUPPRESSOR_PRELOAD_DELAY_MILLISECONDS, type VoicePorts, type VoiceCue, VoiceSession } from "./voice-session.svelte";

const CHANNEL = "500";
const OTHER_CHANNEL = "501";

/** The few RTCPeerConnection members the session uses; ICE and signalling states are driven by the test. */
class FakePeer {
  iceGatheringState: RTCIceGatheringState = "complete";
  iceConnectionState: RTCIceConnectionState = "new";
  signalingState: RTCSignalingState = "stable";
  localDescription: { type: string; sdp: string } | null = null;
  remoteDescription: { type: string; sdp?: string } | null = null;
  transceivers: { trackOrKind: unknown; direction: string | undefined }[] = [];
  /** By transceiver index: the simulcast encodings asked, and the codecs kept. */
  sendEncodings = new Map<number, RTCRtpEncodingParameters[]>();
  codecs = new Map<number, readonly unknown[]>();
  /** The encodings last set on the video sender. */
  videoEncodings: RTCRtpEncodingParameters[] = [];
  /** Tracks put on each sender, by transceiver index. */
  replacedTracksByIndex = new Map<number, unknown[]>();
  isClosed = false;
  /** Senders, by transceiver index, whose `replaceTrack` rejects. */
  failingSenderIndexes = new Set<number>();
  private listeners = new Map<string, ((event: unknown) => void)[]>();

  addTransceiver(trackOrKind: unknown, init?: RTCRtpTransceiverInit) {
    const index = this.transceivers.push({ trackOrKind, direction: init?.direction }) - 1;
    if (init?.sendEncodings) {
      this.sendEncodings.set(index, init.sendEncodings);
      this.videoEncodings = [...init.sendEncodings];
    }
    return {
      // Browsers number mids once the offer is made; the index stands for it.
      mid: String(index),
      setCodecPreferences: (codecs: readonly unknown[]) => void this.codecs.set(index, codecs),
      sender: {
        replaceTrack: (track: unknown) =>
          this.failingSenderIndexes.has(index)
            ? Promise.reject(new Error("replaceTrack failed"))
            : Promise.resolve(void this.replacedTracksAt(index).push(track)),
        getParameters: () => ({ encodings: this.videoEncodings }),
        setParameters: (parameters: { encodings: RTCRtpEncodingParameters[] }) =>
          Promise.resolve(void (this.videoEncodings = parameters.encodings)),
      },
    };
  }
  replacedTracksAt(index: number): unknown[] {
    const tracks = this.replacedTracksByIndex.get(index) ?? [];
    this.replacedTracksByIndex.set(index, tracks);
    return tracks;
  }
  /** On the camera sender (the one with simulcast encodings), or the voice sender without video. */
  get replacedTracks(): unknown[] {
    return this.replacedTracksAt(this.sendEncodings.keys().next().value ?? 0);
  }
  createOffer() {
    return Promise.resolve({ type: "offer", sdp: `offer-${this.transceivers.length}` });
  }
  setLocalDescription(description: { type: string; sdp: string }) {
    this.localDescription = description;
    this.signalingState = "have-local-offer";
    return Promise.resolve();
  }
  setRemoteDescription(description: { type: string; sdp?: string }) {
    this.remoteDescription = description;
    this.signalingState = "stable";
    return Promise.resolve();
  }
  addEventListener(type: string, listener: (event: unknown) => void) {
    this.listeners.set(type, [...(this.listeners.get(type) ?? []), listener]);
  }
  removeEventListener() {}
  getStats() {
    return Promise.resolve(
      new Map([["p", { type: "candidate-pair", id: "p", nominated: true, state: "succeeded", currentRoundTripTime: 0.042 }]]),
    );
  }
  close() {
    this.isClosed = true;
  }
  /** Test side: an ICE state change, or a remote track arriving. */
  setIce(state: RTCIceConnectionState) {
    this.iceConnectionState = state;
    this.listeners.get("iceconnectionstatechange")?.forEach((listener) => listener({}));
  }
  /** The receive transceivers' mids, as the browser numbers them after the send one. */
  receiveTrack(mid: string | null = "1", kind: "audio" | "video" = "audio") {
    this.listeners.get("track")?.forEach((listener) => listener({ track: { kind }, transceiver: { mid } }));
  }
}

function fakeMicrophone() {
  const endedListeners: (() => void)[] = [];
  const track = {
    enabled: true,
    isStopped: false,
    stop: () => (track.isStopped = true),
    addEventListener: (_type: string, listener: () => void) => endedListeners.push(listener),
    /** Test side: the device was unplugged. */
    end: () => endedListeners.forEach((listener) => listener()),
  };
  return { track, stream: { getAudioTracks: () => [track], getTracks: () => [track] } };
}

/** What sessions built outside the harness need besides their own ports. */
const QUIET_PORTS = {
  prepareNoiseSuppressor: () => Promise.resolve("unsupported" as const),
  processMicrophone: () => Promise.resolve(null),
  playTrack: () => ({ setGain: () => {}, setOutputDevice: () => {}, stop: () => {} }),
  meterLevel: () => null,
  amplify: () => null,
  listDevices: () => Promise.resolve([]),
  watchDevices: () => () => {},
  storage: () => null,
  requestScreen: () => Promise.reject(new TypeError("no screen in tests")),
  requestCamera: () => Promise.reject(new TypeError("no camera in tests")),
  listCameras: () => Promise.resolve([]),
  requestSoundSource: () => Promise.reject(new TypeError("no sound source in tests")),
  codecPreferences: () => null,
} satisfies Partial<VoicePorts>;

function memoryStorage(entries: Record<string, string> = {}) {
  const values = new Map(Object.entries(entries));
  return { getItem: (key: string) => values.get(key) ?? null, setItem: (key: string, value: string) => void values.set(key, value), values };
}

/** `hasSound`: whether the person ticked the sound in the browser's picker (and the browser offers it). */
function fakeScreen(hasSound = true) {
  const endedListeners: (() => void)[] = [];
  const track = {
    contentHint: "",
    isStopped: false,
    constraints: null as MediaTrackConstraints | null,
    applyConstraints: (constraints: MediaTrackConstraints) => Promise.resolve(void (track.constraints = constraints)),
    stop: () => (track.isStopped = true),
    addEventListener: (_type: string, listener: () => void) => endedListeners.push(listener),
    /** Test side: the browser's "Stop sharing" button. */
    end: () => endedListeners.forEach((listener) => listener()),
  };
  const sound = { isStopped: false, stop: () => (sound.isStopped = true) };
  const sounds = hasSound ? [sound] : [];
  return { track, sound, stream: { getVideoTracks: () => [track], getAudioTracks: () => sounds, getTracks: () => [track, ...sounds] } };
}

const VP8 = { mimeType: "video/VP8", clockRate: 90_000 };
const H264_CONSTRAINED_BASELINE = {
  mimeType: "video/H264",
  clockRate: 90_000,
  sdpFmtpLine: "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e01f",
};
const OPUS_AND_VP8 = {
  audio: [{ mimeType: "audio/opus", clockRate: 48_000 }],
  video: [VP8],
  receivedVideo: [VP8, H264_CONSTRAINED_BASELINE],
  receivesH264: true,
};

function harness({
  microphoneError,
  storage = null,
  canShowVideo = false,
  screenHasSound = true,
}: {
  microphoneError?: Error;
  storage?: ReturnType<typeof memoryStorage> | null;
  canShowVideo?: boolean;
  screenHasSound?: boolean;
} = {}) {
  const screen = fakeScreen(screenHasSound);
  /** Every camera opened, with the device asked. */
  const cameras: { deviceId: string | null; track: ReturnType<typeof fakeScreen>["track"] }[] = [];
  const cameraFailure: { error: Error | null } = { error: null };
  /** While held, cameras being opened wait for `release`. */
  const cameraGate = { isHeld: false, release: () => {} };
  /** Every audio input opened as a share's sound, with its id. */
  const soundSources: { deviceId: string; track: ReturnType<typeof fakeMicrophone>["track"] }[] = [];
  const frames: ClientFrame[] = [];
  const peers: FakePeer[] = [];
  const cues: VoiceCue[] = [];
  const outputs: { track: MediaStreamTrack; gain: number; deviceId: string | null; isStopped: boolean }[] = [];
  const microphone = fakeMicrophone();
  /** Every microphone handed out, the first one being `microphone`, with what was asked. */
  const microphones: { choice: MicrophoneChoice; track: ReturnType<typeof fakeMicrophone>["track"] }[] = [];
  /** Device ids that are unplugged: asking for them fails as browsers do. */
  const unpluggedDeviceIds = new Set<string>();
  const devices: { list: AudioDevice[]; onChange: (() => void) | null } = { list: [], onChange: null };
  const meter = { level: 0, isStopped: false };
  /** Every meter made, by the track it reads; they all read `meter.level`. */
  const meters: { track: MediaStreamTrack; isStopped: boolean }[] = [];
  /** While held, audio inputs asked as a share's sound wait for `release`. */
  const soundSourceGate = { isHeld: false, release: () => {} };
  const amplifiers: { track: { enabled: boolean }; gain: number; isStopped: boolean }[] = [];
  const gateway = { isUp: true };
  const microphoneFailure = { error: microphoneError };
  /** RNNoise's fate: unsupported unless a test says otherwise, so most tests send the device's own track. */
  const noiseSuppressor: {
    problem: NoiseSuppressorProblem | null;
    /** Loading never ends: a slow network, or a stuck compile. */
    isLoadStuck: boolean;
    startError: Error | null;
    prepareCount: number;
  } = { problem: "unsupported", isLoadStuck: false, startError: null, prepareCount: 0 };
  const processors: {
    input: MediaStreamTrack;
    processing: MicrophoneProcessing;
    track: { enabled: boolean };
    equalizer: EqualizerDecibels | null;
    isStopped: boolean;
    /** Test side: RNNoise died after starting (its worklet failed, or it only gives silence). */
    fail: () => void;
  }[] = [];
  // The casts are limited to these fakes, which implement what the session calls.
  const session = new VoiceSession({
    sendFrame: (frame) => gateway.isUp && frames.push(frame) > 0,
    createPeerConnection: () => {
      const peer = new FakePeer();
      peers.push(peer);
      return peer as unknown as RTCPeerConnection;
    },
    requestMicrophone: (choice) => {
      if (microphoneFailure.error) {
        return Promise.reject(microphoneFailure.error);
      }
      if (choice.deviceId !== null && unpluggedDeviceIds.has(choice.deviceId)) {
        return Promise.reject(Object.assign(new Error("unplugged"), { name: "OverconstrainedError" }));
      }
      const next = microphones.length === 0 ? microphone : fakeMicrophone();
      microphones.push({ choice, track: next.track });
      return Promise.resolve(next.stream as unknown as MediaStream);
    },
    prepareNoiseSuppressor: () => {
      noiseSuppressor.prepareCount += 1;
      return noiseSuppressor.isLoadStuck ? new Promise(() => {}) : Promise.resolve(noiseSuppressor.problem);
    },
    processMicrophone: (input, processing, onFailure) => {
      if (processing.isNoiseSuppressorOn && noiseSuppressor.startError) {
        return Promise.reject(noiseSuppressor.startError);
      }
      const processor = { input, processing, track: { enabled: true }, equalizer: processing.equalizer, isStopped: false, fail: onFailure };
      processors.push(processor);
      return Promise.resolve({
        track: processor.track as unknown as MediaStreamTrack,
        setEqualizer: (equalizer) => (processor.equalizer = equalizer),
        stop: () => (processor.isStopped = true),
      });
    },
    playTrack: (track) => {
      const output = { track, gain: 1, deviceId: null as string | null, isStopped: false };
      outputs.push(output);
      return {
        setGain: (gain) => (output.gain = gain),
        setOutputDevice: (deviceId) => (output.deviceId = deviceId),
        stop: () => (output.isStopped = true),
      };
    },
    meterLevel: (track) => {
      const made = { track, isStopped: false };
      meters.push(made);
      return {
        level: () => meter.level,
        stop: () => {
          meter.isStopped = true;
          made.isStopped = true;
        },
      };
    },
    amplify: (_track, gain) => {
      const amplifier = { track: { enabled: true }, gain, isStopped: false };
      amplifiers.push(amplifier);
      return {
        track: amplifier.track as unknown as MediaStreamTrack,
        setGain: (next) => (amplifier.gain = next),
        stop: () => (amplifier.isStopped = true),
      };
    },
    listDevices: () => Promise.resolve(devices.list),
    watchDevices: (onChange) => {
      devices.onChange = onChange;
      return () => (devices.onChange = null);
    },
    storage: () => storage,
    requestScreen: () => Promise.resolve(screen.stream as unknown as MediaStream),
    requestCamera: (deviceId) => {
      if (cameraFailure.error) {
        return Promise.reject(cameraFailure.error);
      }
      const opened = fakeScreen(false);
      cameras.push({ deviceId, track: opened.track });
      const stream = opened.stream as unknown as MediaStream;
      return cameraGate.isHeld ? new Promise<MediaStream>((resolve) => (cameraGate.release = () => resolve(stream))) : Promise.resolve(stream);
    },
    listCameras: () => Promise.resolve([{ deviceId: "cam-1", label: "FaceTime HD Camera" }]),
    requestSoundSource: (deviceId) => {
      if (unpluggedDeviceIds.has(deviceId)) {
        return Promise.reject(Object.assign(new Error("unplugged"), { name: "OverconstrainedError" }));
      }
      const source = fakeMicrophone();
      soundSources.push({ deviceId, track: source.track });
      const opened = source.stream as unknown as MediaStream;
      return soundSourceGate.isHeld
        ? new Promise<MediaStream>((resolve) => (soundSourceGate.release = () => resolve(opened)))
        : Promise.resolve(opened);
    },
    codecPreferences: () => (canShowVideo ? OPUS_AND_VP8 : null),
  });
  session.onCue = (cue) => cues.push(cue);
  const lastPeer = () => {
    const peer = peers.at(-1);
    if (!peer) {
      throw new Error("no peer connection yet");
    }
    return peer;
  };
  /** Joins, answers and connects: the usual path. */
  async function connect(channelId = CHANNEL) {
    await session.join(channelId);
    await session.applyAnswer(channelId, session.currentOfferId, "answer");
    lastPeer().setIce("connected");
  }
  const joins = () => frames.filter((frame) => frame.op === "voice_join");
  return {
    session,
    frames,
    joins,
    peers,
    lastPeer,
    cues,
    outputs,
    microphone,
    microphones,
    unpluggedDeviceIds,
    devices,
    meter,
    meters,
    soundSourceGate,
    amplifiers,
    microphoneFailure,
    noiseSuppressor,
    processors,
    gateway,
    connect,
    screen,
    soundSources,
    cameras,
    cameraFailure,
    cameraGate,
  };
}

const flush = () => vi.advanceTimersByTimeAsync(0);

describe("VoiceSession", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("offers one send line, then the receive slots, once ICE gathering is complete", async () => {
    const { session, joins, lastPeer, microphone } = harness();
    await session.join(CHANNEL);
    const peer = lastPeer();
    expect(peer.transceivers[0]).toEqual({ trackOrKind: microphone.track, direction: "sendonly" });
    expect(peer.transceivers.slice(1)).toHaveLength(VOICE_RECEIVE_SLOTS);
    expect(peer.transceivers.slice(1).every((line) => line.trackOrKind === "audio" && line.direction === "recvonly")).toBe(true);
    expect(joins()).toEqual([
      {
        op: "voice_join",
        d: { channel_id: CHANNEL, offer_id: session.currentOfferId, sdp_offer: "offer-17", self_mute: false, self_deaf: false },
      },
    ]);
    expect(session.phase).toBe("connecting");
  });

  it("connects on the answer and ICE, with the join sound once", async () => {
    const { session, lastPeer, cues, connect } = harness();
    await connect();
    expect(lastPeer().remoteDescription).toEqual({ type: "answer", sdp: "answer" });
    expect(session.phase).toBe("connected");
    expect(cues).toEqual(["self-join"]);
    await flush();
    expect(session.roundTripMilliseconds).toBe(42);
  });

  it("starts the call's clock when media first flows, and stops it on leaving", async () => {
    const { session, connect } = harness();
    await session.join(CHANNEL);
    expect(session.joinedAt).toBeNull();
    await connect();
    expect(session.joinedAt).toEqual(expect.any(Number));
    session.leave();
    expect(session.joinedAt).toBeNull();
  });

  it("ignores an answer for another channel or with no offer waiting", async () => {
    const { session, lastPeer } = harness();
    await session.join(CHANNEL);
    const offerId = session.currentOfferId;
    await session.applyAnswer(OTHER_CHANNEL, offerId, "answer");
    expect(lastPeer().remoteDescription).toBeNull();
    await session.applyAnswer(CHANNEL, offerId, "answer");
    await session.applyAnswer(CHANNEL, offerId, "second answer");
    expect(lastPeer().remoteDescription?.sdp).toBe("answer");
  });

  it("applies only the answer to its latest offer, and ignores a refusal of an older one", async () => {
    const { session, joins, lastPeer, connect } = harness();
    await connect();
    lastPeer().setIce("failed");
    await flush();
    // A reconnection sent a second offer: the answer to the first one arrives late.
    const [first, second] = joins().map((frame) => (frame.op === "voice_join" ? frame.d.offer_id : -1));
    expect(second).not.toBe(first);
    await session.applyAnswer(CHANNEL, first ?? -1, "stale answer");
    expect(lastPeer().remoteDescription).toBeNull();
    session.refuse(CHANNEL, first ?? -1, "rate_limited");
    expect(session.phase).toBe("reconnecting");
    await session.applyAnswer(CHANNEL, second ?? -1, "fresh answer");
    expect(lastPeer().remoteDescription?.sdp).toBe("fresh answer");
  });

  it("mutes by stopping the track and telling the instance; deafening also mutes every voice", async () => {
    const { session, frames, outputs, microphone, lastPeer, connect, cues } = harness();
    await connect();
    lastPeer().receiveTrack();
    await session.toggleMicrophone();
    expect(microphone.track.enabled).toBe(false);
    expect(frames.at(-1)).toEqual({ op: "voice_state", d: { self_mute: true, self_deaf: false } });
    await session.toggleMicrophone();
    session.toggleDeafened();
    expect(outputs[0]?.gain).toBe(0);
    expect(microphone.track.enabled).toBe(false);
    expect(frames.at(-1)).toEqual({ op: "voice_state", d: { self_mute: true, self_deaf: true } });
    session.toggleDeafened();
    expect(outputs[0]?.gain).toBe(1);
    expect(microphone.track.enabled).toBe(true);
    expect(cues.slice(1)).toEqual(["mute", "unmute", "deafen", "undeafen"]);
  });

  it("keeps the toggles while not connected, without sending anything", () => {
    const { session, frames } = harness();
    session.toggleDeafened();
    expect(session.toggles).toMatchObject({ isDeafened: true, isMicrophoneMuted: true });
    expect(frames).toEqual([]);
  });

  it("joins to listen when there is no microphone, shown muted with the reason", async () => {
    const missing = Object.assign(new Error("none"), { name: "NotFoundError" });
    const { session, joins, lastPeer } = harness({ microphoneError: missing });
    await session.join(CHANNEL);
    expect(lastPeer().transceivers[0]).toEqual({ trackOrKind: "audio", direction: "sendonly" });
    expect(joins()[0]).toMatchObject({ d: { self_mute: true } });
    expect(session.microphoneProblem).toBe("missing");
    expect(session.isMicrophoneMuted).toBe(true);
  });

  it("asks for the microphone again when unmuting without one, and keeps it muted if refused", async () => {
    const denied = Object.assign(new Error("no"), { name: "NotAllowedError" });
    const { session, connect, frames } = harness({ microphoneError: denied });
    await connect();
    const sentBefore = frames.length;
    await session.toggleMicrophone();
    expect(session.isMicrophoneMuted).toBe(true);
    expect(session.microphoneProblem).toBe("denied");
    expect(frames).toHaveLength(sentBefore);
  });

  it("starts sending once a microphone is allowed, without renegotiating", async () => {
    const denied = Object.assign(new Error("no"), { name: "NotAllowedError" });
    const { session, connect, frames, lastPeer, joins, microphone, microphoneFailure } = harness({ microphoneError: denied });
    await connect();
    microphoneFailure.error = undefined;
    await session.toggleMicrophone();
    expect(lastPeer().replacedTracks).toEqual([microphone.track]);
    expect(session.microphoneProblem).toBeNull();
    expect(session.isMicrophoneMuted).toBe(false);
    expect(frames.at(-1)).toEqual({ op: "voice_state", d: { self_mute: false, self_deaf: false } });
    expect(joins()).toHaveLength(1);
  });

  it("leaves: tells the instance, closes everything and frees the microphone", async () => {
    const { session, frames, lastPeer, microphone, connect, cues } = harness();
    await connect();
    session.leave();
    expect(frames.at(-1)).toEqual({ op: "voice_leave" });
    expect(lastPeer().isClosed).toBe(true);
    expect(microphone.track.isStopped).toBe(true);
    expect(session.phase).toBe("idle");
    expect(session.channelId).toBeNull();
    expect(cues.at(-1)).toBe("self-leave");
  });

  it("moves to another channel with a fresh offer, keeping the microphone", async () => {
    const { session, joins, peers, connect, microphone } = harness();
    await connect();
    await session.join(OTHER_CHANNEL);
    expect(peers[0]?.isClosed).toBe(true);
    expect(joins().at(-1)).toMatchObject({ d: { channel_id: OTHER_CHANNEL } });
    expect(microphone.track.isStopped).toBe(false);
  });

  it("stops on a refusal, says why, and ends any old connection", async () => {
    const { session, frames } = harness();
    await session.join(CHANNEL);
    session.refuse(CHANNEL, session.currentOfferId, "channel_full");
    expect(frames.at(-1)).toEqual({ op: "voice_leave" });
    expect(session.phase).toBe("idle");
    expect(session.problem).toEqual({ kind: "refused", channelId: CHANNEL, reason: "channel_full" });
  });

  it("refuses at once, without asking for the microphone, when the instance has no voice", async () => {
    const { session, frames, peers } = harness();
    session.isVoiceEnabledOnInstance = false;
    await session.join(CHANNEL);
    expect(frames).toEqual([]);
    expect(peers).toEqual([]);
    expect(session.phase).toBe("idle");
    expect(session.problem).toEqual({ kind: "refused", channelId: CHANNEL, reason: "voice_unavailable" });
  });

  it("does not reconnect when voice moved to another tab or device", async () => {
    const { session, joins, connect } = harness();
    await connect();
    session.disconnectedByServer(CHANNEL, "moved_elsewhere");
    await vi.advanceTimersByTimeAsync(10_000);
    expect(session.phase).toBe("idle");
    expect(joins()).toHaveLength(1);
    expect(session.problem).toEqual({ kind: "disconnected", channelId: CHANNEL, reason: "moved_elsewhere" });
  });

  it("reconnects once after a media timeout, then shows the error", async () => {
    const { session, joins, connect } = harness();
    await connect();
    session.disconnectedByServer(CHANNEL, "media_timeout");
    await flush();
    expect(session.phase).toBe("reconnecting");
    expect(joins()).toHaveLength(2);
    session.disconnectedByServer(CHANNEL, "media_timeout");
    expect(session.phase).toBe("idle");
    expect(session.problem).toMatchObject({ kind: "disconnected", reason: "media_timeout" });
  });

  it("retries once per connection: a media timeout after audio came back retries again", async () => {
    const { session, joins, lastPeer, connect } = harness();
    await connect();
    session.disconnectedByServer(CHANNEL, "media_timeout");
    await flush();
    await session.applyAnswer(CHANNEL, session.currentOfferId, "answer");
    lastPeer().setIce("connected");
    expect(session.phase).toBe("connected");
    session.disconnectedByServer(CHANNEL, "media_timeout");
    await flush();
    expect(session.phase).toBe("reconnecting");
    expect(joins()).toHaveLength(3);
  });

  it("sends a mute made while the gateway was resuming once it is back", async () => {
    const { session, frames, joins, gateway, connect } = harness();
    await connect();
    gateway.isUp = false;
    await session.toggleMicrophone();
    expect(frames.some((frame) => frame.op === "voice_state")).toBe(false);
    gateway.isUp = true;
    session.noteGatewayResumed();
    await flush();
    expect(joins()).toHaveLength(1);
    expect(frames.at(-1)).toEqual({ op: "voice_state", d: { self_mute: true, self_deaf: false } });
    session.noteGatewayResumed();
    expect(frames.filter((frame) => frame.op === "voice_state")).toHaveLength(1);
  });

  it("stops the second microphone stream of a quick second join", async () => {
    const pending: ((stream: MediaStream) => void)[] = [];
    const microphones = [fakeMicrophone(), fakeMicrophone()];
    const session = new VoiceSession({
      sendFrame: () => true,
      createPeerConnection: () => new FakePeer() as unknown as RTCPeerConnection,
      requestMicrophone: () => new Promise((resolve) => pending.push(resolve)),
      ...QUIET_PORTS,
    });
    const first = session.join(CHANNEL);
    const second = session.join(OTHER_CHANNEL);
    // Both ask once RNNoise's support is known.
    await flush();
    pending[0]?.(microphones[0]?.stream as unknown as MediaStream);
    await first;
    pending[1]?.(microphones[1]?.stream as unknown as MediaStream);
    await second;
    expect(microphones[0]?.track.isStopped).toBe(false);
    expect(microphones[1]?.track.isStopped).toBe(true);
    expect(session.channelId).toBe(OTHER_CHANNEL);
  });

  it("offers again when ICE stays disconnected for 3 seconds, not before", async () => {
    const { session, joins, lastPeer, connect } = harness();
    await connect();
    lastPeer().setIce("disconnected");
    await vi.advanceTimersByTimeAsync(2_999);
    expect(joins()).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(session.phase).toBe("reconnecting");
    expect(joins()).toHaveLength(2);
  });

  it("lets a short ICE hiccup heal by itself", async () => {
    const { joins, lastPeer, connect } = harness();
    await connect();
    lastPeer().setIce("disconnected");
    await vi.advanceTimersByTimeAsync(1_000);
    lastPeer().setIce("connected");
    await vi.advanceTimersByTimeAsync(5_000);
    expect(joins()).toHaveLength(1);
  });

  it("says the voice port may be closed when a first join never gets audio", async () => {
    const { session, frames, lastPeer } = harness();
    await session.join(CHANNEL);
    await session.applyAnswer(CHANNEL, session.currentOfferId, "answer");
    lastPeer().setIce("failed");
    expect(session.problem).toEqual({ kind: "unreachable", channelId: CHANNEL });
    expect(frames.at(-1)).toEqual({ op: "voice_leave" });
  });

  it("says the instance did not answer after 15 seconds without an answer", async () => {
    const { session } = harness();
    await session.join(CHANNEL);
    await vi.advanceTimersByTimeAsync(15_000);
    expect(session.problem).toEqual({ kind: "no-answer", channelId: CHANNEL });
  });

  it("waits for the gateway, then offers on its next ready", async () => {
    const { session, joins, gateway } = harness();
    gateway.isUp = false;
    await session.join(CHANNEL);
    expect(joins()).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(20_000);
    expect(session.problem).toBeNull();
    gateway.isUp = true;
    session.noteGatewayReady();
    await flush();
    expect(joins()).toHaveLength(1);
  });

  it("offers again after a resume only if audio stopped", async () => {
    const { session, joins, lastPeer, connect } = harness();
    await connect();
    session.noteGatewayResumed();
    await flush();
    expect(joins()).toHaveLength(1);
    lastPeer().setIce("checking");
    session.noteGatewayResumed();
    await flush();
    expect(joins()).toHaveLength(2);
  });

  it("offers again when the instance drops your state, unless it says why", async () => {
    const first = harness();
    await first.connect();
    first.session.noteOwnStateDropped(CHANNEL);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(first.joins()).toHaveLength(2);

    const second = harness();
    await second.connect();
    second.session.noteOwnStateDropped(CHANNEL);
    second.session.disconnectedByServer(CHANNEL, "permissions_changed");
    await vi.advanceTimersByTimeAsync(5_000);
    expect(second.joins()).toHaveLength(1);
    expect(second.session.problem).toMatchObject({ reason: "permissions_changed" });
  });

  it("says when the browser has no WebRTC", async () => {
    const { session } = harness();
    const unsupported = new VoiceSession({
      sendFrame: () => true,
      createPeerConnection: () => null,
      requestMicrophone: () => Promise.reject(new TypeError("none")),
      ...QUIET_PORTS,
    });
    await unsupported.join(CHANNEL);
    expect(unsupported.problem).toEqual({ kind: "unsupported" });
    expect(unsupported.phase).toBe("idle");
    expect(session.problem).toBeNull();
  });

  it("retries the channel of a problem", async () => {
    const { session, joins } = harness();
    await session.join(CHANNEL);
    session.refuse(CHANNEL, session.currentOfferId, "rate_limited");
    session.retry();
    await flush();
    expect(session.problem).toBeNull();
    expect(joins()).toHaveLength(2);
  });

  describe("comfort (stage 16.3)", () => {
    /** RMS for a level in dBFS. */
    const levelAt = (decibels: number) => 10 ** (decibels / 20);

    it("plays each slot at the volume of the person it carries, and forgets who on a new answer", async () => {
      const { session, outputs, lastPeer, connect } = harness();
      await connect();
      lastPeer().receiveTrack("1");
      lastPeer().receiveTrack("2");
      session.setPersonVolume("7", 150);
      session.assignSlot(CHANNEL, "1", "7");
      expect(outputs.map((output) => output.gain)).toEqual([1.5, 1]);
      session.togglePersonMuted("7");
      expect(outputs[0]?.gain).toBe(0);
      // The slot now carries someone else.
      session.assignSlot(CHANNEL, "1", "8");
      expect(outputs[0]?.gain).toBe(1);
      session.assignSlot(CHANNEL, "2", "7");
      expect(outputs[1]?.gain).toBe(0);
      // Another channel's assignment is not this media session's.
      session.assignSlot(OTHER_CHANNEL, "1", "7");
      expect(outputs[0]?.gain).toBe(1);
      // A fresh answer: the mapping is gone until the server assigns again.
      session.noteGatewayReady();
      await flush();
      await session.applyAnswer(CHANNEL, session.currentOfferId, "answer");
      lastPeer().receiveTrack("2");
      expect(outputs.at(-1)?.gain).toBe(1);
    });

    it("applies the output volume to every voice, and deafen still silences all", async () => {
      const { session, outputs, lastPeer, connect } = harness();
      await connect();
      lastPeer().receiveTrack("1");
      session.setPersonVolume("7", 200);
      session.assignSlot(CHANNEL, "1", "7");
      session.updateSettings({ ...session.settings, outputVolumePercent: 50 });
      expect(outputs[0]?.gain).toBe(1);
      session.toggleDeafened();
      expect(outputs[0]?.gain).toBe(0);
    });

    it("routes voices to the chosen output, and to the default one while it is unplugged", async () => {
      const { session, outputs, lastPeer, connect, devices } = harness();
      session.updateSettings({ ...session.settings, outputDeviceId: "headset" });
      devices.list = [{ kind: "audiooutput", deviceId: "headset", label: "Casque" }];
      await connect();
      lastPeer().receiveTrack("1");
      expect(outputs[0]?.deviceId).toBe("headset");
      devices.list = [{ kind: "audiooutput", deviceId: "speakers", label: "Haut-parleurs" }];
      devices.onChange?.();
      await flush();
      expect(session.isOutputDeviceMissing).toBe(true);
      expect(outputs[0]?.deviceId).toBeNull();
      devices.list = [{ kind: "audiooutput", deviceId: "headset", label: "Casque" }];
      devices.onChange?.();
      await flush();
      expect(session.isOutputDeviceMissing).toBe(false);
      expect(outputs[0]?.deviceId).toBe("headset");
    });

    it("sends only while the push-to-talk key is held, then after the release delay", async () => {
      const { session, microphone, connect, cues, meter } = harness();
      session.updateSettings({
        ...session.settings,
        inputMode: "push-to-talk",
        pushToTalkKey: { code: "ControlRight", label: "Ctrl droit" },
        pushToTalkReleaseDelayMilliseconds: 200,
        arePushToTalkSoundsOn: true,
      });
      await connect();
      meter.level = levelAt(-20);
      await vi.advanceTimersByTimeAsync(40);
      expect(microphone.track.enabled).toBe(false);
      expect(session.isSelfSpeaking).toBe(false);
      session.pressPushToTalk();
      session.pressPushToTalk();
      expect(microphone.track.enabled).toBe(true);
      await vi.advanceTimersByTimeAsync(40);
      expect(session.isSelfSpeaking).toBe(true);
      session.releasePushToTalk();
      await vi.advanceTimersByTimeAsync(199);
      expect(microphone.track.enabled).toBe(true);
      await vi.advanceTimersByTimeAsync(1);
      expect(microphone.track.enabled).toBe(false);
      expect(cues.filter((cue) => cue.startsWith("push-to-talk"))).toEqual(["push-to-talk-press", "push-to-talk-release"]);
    });

    it("keeps the microphone muted whatever push-to-talk does, and ignores the key outside a call", async () => {
      const { session, microphone, connect, cues } = harness();
      session.updateSettings({ ...session.settings, inputMode: "push-to-talk", arePushToTalkSoundsOn: true });
      session.pressPushToTalk();
      await connect();
      expect(microphone.track.enabled).toBe(false);
      await session.toggleMicrophone();
      session.pressPushToTalk();
      expect(microphone.track.enabled).toBe(false);
      expect(cues.filter((cue) => cue.startsWith("push-to-talk"))).toEqual([]);
    });

    it("opens the manual sensitivity gate above the threshold and holds it a quarter second", async () => {
      const { session, microphone, connect, meter } = harness();
      session.updateSettings({ ...session.settings, isSensitivityAutomatic: false, sensitivityThresholdDecibels: -40 });
      await connect();
      meter.level = levelAt(-60);
      await vi.advanceTimersByTimeAsync(40);
      expect(microphone.track.enabled).toBe(false);
      meter.level = levelAt(-30);
      await vi.advanceTimersByTimeAsync(20);
      expect(microphone.track.enabled).toBe(true);
      expect(session.isSelfSpeaking).toBe(true);
      meter.level = levelAt(-60);
      await vi.advanceTimersByTimeAsync(200);
      expect(microphone.track.enabled).toBe(true);
      await vi.advanceTimersByTimeAsync(80);
      expect(microphone.track.enabled).toBe(false);
      expect(session.isSelfSpeaking).toBe(false);
      // Automatic: no gate in the client.
      session.updateSettings({ ...session.settings, isSensitivityAutomatic: true });
      expect(microphone.track.enabled).toBe(true);
    });

    it("keeps the manual gate open in a hidden tab, where timers are throttled", async () => {
      const { session, microphone, connect, meter } = harness();
      session.updateSettings({ ...session.settings, isSensitivityAutomatic: false, sensitivityThresholdDecibels: -40 });
      await connect();
      meter.level = levelAt(-60);
      await vi.advanceTimersByTimeAsync(40);
      expect(microphone.track.enabled).toBe(false);
      vi.stubGlobal("document", { visibilityState: "hidden" });
      try {
        await vi.advanceTimersByTimeAsync(20);
        expect(microphone.track.enabled).toBe(true);
      } finally {
        vi.unstubAllGlobals();
        vi.stubGlobal("navigator", { languages: ["en-GB"] });
      }
      await vi.advanceTimersByTimeAsync(20);
      expect(microphone.track.enabled).toBe(false);
    });

    it("compares the level after the input volume", async () => {
      const { session, connect, meter, amplifiers } = harness();
      session.updateSettings({ ...session.settings, isSensitivityAutomatic: false, sensitivityThresholdDecibels: -40 });
      await connect();
      meter.level = levelAt(-44);
      await vi.advanceTimersByTimeAsync(20);
      expect(session.isSelfSpeaking).toBe(false);
      // 200 % is about +6 dB.
      session.updateSettings({ ...session.settings, inputVolumePercent: 200 });
      await vi.advanceTimersByTimeAsync(20);
      expect(session.isSelfSpeaking).toBe(true);
      expect(amplifiers[0]?.track.enabled).toBe(true);
    });

    it("sends the amplified track for an input volume other than 100 %, without renegotiating", async () => {
      const { session, connect, lastPeer, amplifiers, microphone, joins } = harness();
      await connect();
      session.updateSettings({ ...session.settings, inputVolumePercent: 150 });
      await flush();
      expect(amplifiers).toHaveLength(1);
      expect(amplifiers[0]?.gain).toBe(1.5);
      expect(lastPeer().replacedTracks.at(-1)).toBe(amplifiers[0]?.track);
      session.updateSettings({ ...session.settings, inputVolumePercent: 80 });
      expect(amplifiers).toHaveLength(1);
      expect(amplifiers[0]?.gain).toBe(0.8);
      session.updateSettings({ ...session.settings, inputVolumePercent: 100 });
      await flush();
      expect(amplifiers[0]?.isStopped).toBe(true);
      expect(lastPeer().replacedTracks.at(-1)).toBe(microphone.track);
      expect(joins()).toHaveLength(1);
    });

    it("switches the microphone live when another one or noise suppression is chosen", async () => {
      const { session, connect, lastPeer, microphones, joins } = harness();
      await connect();
      session.updateSettings({ ...session.settings, inputDeviceId: "usb", noiseSuppression: "off" });
      await flush();
      expect(microphones.map((entry) => entry.choice)).toEqual([
        { deviceId: null, isBrowserNoiseSuppressionOn: true, isAutomaticGainOn: true },
        { deviceId: "usb", isBrowserNoiseSuppressionOn: false, isAutomaticGainOn: true },
      ]);
      expect(microphones[0]?.track.isStopped).toBe(true);
      expect(lastPeer().replacedTracks.at(-1)).toBe(microphones[1]?.track);
      expect(joins()).toHaveLength(1);
    });

    it("falls back to the default microphone when the remembered one is unplugged, and says so", async () => {
      const { session, connect, microphones, unpluggedDeviceIds, devices, lastPeer } = harness();
      session.updateSettings({ ...session.settings, inputDeviceId: "usb" });
      unpluggedDeviceIds.add("usb");
      await connect();
      expect(microphones.map((entry) => entry.choice.deviceId)).toEqual([null]);
      expect(session.isInputDeviceMissing).toBe(true);
      // Plugged back in: it is used again.
      unpluggedDeviceIds.clear();
      devices.list = [{ kind: "audioinput", deviceId: "usb", label: "Micro USB" }];
      devices.onChange?.();
      await flush();
      expect(microphones.map((entry) => entry.choice.deviceId)).toEqual([null, "usb"]);
      expect(session.isInputDeviceMissing).toBe(false);
      // Unplugged mid-call: its track ends, and the default one takes over.
      unpluggedDeviceIds.add("usb");
      microphones[1]?.track.end();
      await flush();
      expect(microphones.map((entry) => entry.choice.deviceId)).toEqual([null, "usb", null]);
      expect(session.isInputDeviceMissing).toBe(true);
      expect(lastPeer().replacedTracks.at(-1)).toBe(microphones[2]?.track);
    });

    it("tells the instance when the only microphone is unplugged, and recovers when it is back", async () => {
      const { session, connect, microphones, microphoneFailure, devices, lastPeer, frames } = harness();
      await connect();
      const states = () => frames.filter((frame) => frame.op === "voice_state");
      microphoneFailure.error = Object.assign(new Error("gone"), { name: "NotFoundError" });
      microphones[0]?.track.end();
      await flush();
      expect(session.isMicrophoneMuted).toBe(true);
      expect(session.microphoneProblem).toBe("missing");
      expect(lastPeer().replacedTracks.at(-1)).toBeNull();
      expect(states().at(-1)).toEqual({ op: "voice_state", d: { self_mute: true, self_deaf: false } });
      microphoneFailure.error = undefined;
      devices.onChange?.();
      await flush();
      expect(session.isMicrophoneMuted).toBe(false);
      expect(session.microphoneProblem).toBeNull();
      expect(lastPeer().replacedTracks.at(-1)).toBe(microphones[1]?.track);
      expect(states().at(-1)).toEqual({ op: "voice_state", d: { self_mute: false, self_deaf: false } });
    });

    it("tests the microphone outside a call, and reads the live one during a call", async () => {
      const { session, connect, microphones, meter } = harness();
      expect(session.microphoneDecibels()).toBeNull();
      await session.startMicrophoneTest();
      meter.level = levelAt(-30);
      expect(session.microphoneDecibels()).toBeCloseTo(-30);
      session.stopMicrophoneTest();
      expect(microphones[0]?.track.isStopped).toBe(true);
      expect(session.microphoneDecibels()).toBeNull();
      await connect();
      expect(session.isMicrophoneLive).toBe(true);
      expect(session.microphoneDecibels()).toBeCloseTo(-30);
    });

    it("frees the older microphone when test starts overlap", async () => {
      const { session, microphones } = harness();
      const first = session.startMicrophoneTest();
      session.stopMicrophoneTest();
      const second = session.startMicrophoneTest();
      await Promise.all([first, second]);
      expect(microphones).toHaveLength(2);
      expect(microphones[0]?.track.isStopped).toBe(true);
      expect(microphones[1]?.track.isStopped).toBe(false);
      // Two quick restarts (another microphone, then noise suppression) keep only the last one.
      session.updateSettings({ ...session.settings, inputDeviceId: "usb" });
      session.updateSettings({ ...session.settings, noiseSuppression: "off" });
      await flush();
      expect(microphones.slice(0, -1).every((entry) => entry.track.isStopped)).toBe(true);
      expect(microphones.at(-1)?.track.isStopped).toBe(false);
      session.stopMicrophoneTest();
      expect(microphones.every((entry) => entry.track.isStopped)).toBe(true);
    });

    it("sends the microphone through RNNoise, with the browser's own suppression off", async () => {
      const { session, connect, microphones, noiseSuppressor, processors, lastPeer } = harness();
      noiseSuppressor.problem = null;
      await connect();
      expect(microphones[0]?.choice).toEqual({ deviceId: null, isBrowserNoiseSuppressionOn: false, isAutomaticGainOn: true });
      expect(processors.map((processor) => processor.processing)).toEqual([{ isNoiseSuppressorOn: true, equalizer: null }]);
      expect(processors[0]?.input).toBe(microphones[0]?.track);
      expect(lastPeer().transceivers[0]?.trackOrKind).toBe(processors[0]?.track);
      expect(session.noiseSuppressorProblem).toBeNull();
    });

    it("falls back to the browser's suppression where RNNoise cannot run, and says why", async () => {
      const { session, connect, microphone, microphones, processors, lastPeer } = harness();
      await connect();
      expect(session.noiseSuppressorProblem).toBe("unsupported");
      expect(microphones[0]?.choice.isBrowserNoiseSuppressionOn).toBe(true);
      expect(processors).toHaveLength(0);
      expect(lastPeer().transceivers[0]?.trackOrKind).toBe(microphone.track);
    });

    it("opens the microphone again with the browser's suppression when RNNoise fails to start", async () => {
      const { session, connect, microphones, noiseSuppressor, processors, lastPeer } = harness();
      noiseSuppressor.problem = null;
      noiseSuppressor.startError = new Error("worklet refused");
      await connect();
      expect(session.noiseSuppressorProblem).toBe("failed");
      expect(microphones.map((entry) => entry.choice.isBrowserNoiseSuppressionOn)).toEqual([false, true]);
      expect(microphones[0]?.track.isStopped).toBe(true);
      expect(processors).toHaveLength(0);
      expect(lastPeer().transceivers[0]?.trackOrKind).toBe(microphones[1]?.track);
      // Choosing again tries again.
      noiseSuppressor.startError = null;
      session.updateSettings({ ...session.settings, noiseSuppression: "browser" });
      session.updateSettings({ ...session.settings, noiseSuppression: "advanced" });
      await flush();
      expect(session.noiseSuppressorProblem).toBeNull();
      expect(lastPeer().replacedTracks.at(-1)).toBe(processors.at(-1)?.track);
    });

    it("counts a refused sample rate (Firefox) as unsupported, so it is not retried on every microphone", async () => {
      const { session, connect, microphones, noiseSuppressor } = harness();
      noiseSuppressor.problem = null;
      noiseSuppressor.startError = Object.assign(new Error("sample rates differ"), { name: "NotSupportedError" });
      await connect();
      expect(session.noiseSuppressorProblem).toBe("unsupported");
      expect(microphones.map((entry) => entry.choice.isBrowserNoiseSuppressionOn)).toEqual([false, true]);
    });

    it("joins with the browser's filter when RNNoise takes over 3 seconds to load, without giving up on it", async () => {
      const { session, microphones, noiseSuppressor } = harness();
      noiseSuppressor.problem = null;
      noiseSuppressor.isLoadStuck = true;
      const joining = session.join(CHANNEL);
      await vi.advanceTimersByTimeAsync(2_999);
      expect(microphones).toHaveLength(0);
      await vi.advanceTimersByTimeAsync(1);
      await joining;
      expect(microphones[0]?.choice.isBrowserNoiseSuppressionOn).toBe(true);
      expect(session.noiseSuppressorProblem).toBeNull();
    });

    it("loads RNNoise ahead of the first join, only when it is chosen", () => {
      const { session, noiseSuppressor } = harness();
      noiseSuppressor.problem = null;
      session.preloadNoiseSuppressor();
      expect(noiseSuppressor.prepareCount).toBe(1);
      session.updateSettings({ ...session.settings, noiseSuppression: "browser" });
      session.preloadNoiseSuppressor();
      expect(noiseSuppressor.prepareCount).toBe(1);
    });

    it("preloads RNNoise only a minute after the start, if the instance has voice and nobody cancelled", () => {
      const { session, noiseSuppressor } = harness();
      noiseSuppressor.problem = null;
      session.preloadNoiseSuppressorAfterStart();
      vi.advanceTimersByTime(NOISE_SUPPRESSOR_PRELOAD_DELAY_MILLISECONDS - 1);
      expect(noiseSuppressor.prepareCount).toBe(0);
      vi.advanceTimersByTime(1);
      expect(noiseSuppressor.prepareCount).toBe(1);

      session.preloadNoiseSuppressorAfterStart()();
      session.isVoiceEnabledOnInstance = false;
      session.preloadNoiseSuppressorAfterStart();
      vi.advanceTimersByTime(NOISE_SUPPRESSOR_PRELOAD_DELAY_MILLISECONDS);
      expect(noiseSuppressor.prepareCount).toBe(1);
    });

    it("falls back to the browser's filter when RNNoise dies during a call", async () => {
      const { session, connect, microphones, noiseSuppressor, processors, lastPeer, joins } = harness();
      noiseSuppressor.problem = null;
      await connect();
      processors[0]?.fail();
      await flush();
      expect(session.noiseSuppressorProblem).toBe("failed");
      expect(processors[0]?.isStopped).toBe(true);
      expect(microphones.map((entry) => entry.choice.isBrowserNoiseSuppressionOn)).toEqual([false, true]);
      expect(lastPeer().replacedTracks.at(-1)).toBe(microphones[1]?.track);
      expect(joins()).toHaveLength(1);
    });

    it("reopens the microphone test with the browser's filter when RNNoise dies, and ignores a chain already gone", async () => {
      const { session, microphones, noiseSuppressor, processors } = harness();
      noiseSuppressor.problem = null;
      await session.startMicrophoneTest();
      processors[0]?.fail();
      await flush();
      expect(session.isMicrophoneTestRunning).toBe(true);
      expect(microphones.map((entry) => entry.choice.isBrowserNoiseSuppressionOn)).toEqual([false, true]);
      // A late report from the stopped chain changes nothing.
      processors[0]?.fail();
      await flush();
      expect(microphones).toHaveLength(2);
    });

    it("builds no processing and loads nothing when everything is off", async () => {
      const { session, connect, microphone, noiseSuppressor, processors, lastPeer } = harness();
      session.updateSettings({ ...session.settings, noiseSuppression: "off" });
      await connect();
      expect(noiseSuppressor.prepareCount).toBe(0);
      expect(processors).toHaveLength(0);
      expect(lastPeer().transceivers[0]?.trackOrKind).toBe(microphone.track);
    });

    it("turns the voice enhancement on live: gain control off, the chain sent, no renegotiation", async () => {
      const { session, connect, microphones, processors, lastPeer, joins } = harness();
      session.updateSettings({ ...session.settings, noiseSuppression: "browser" });
      await connect();
      session.updateSettings({ ...session.settings, isVoiceEnhancementOn: true });
      await flush();
      expect(microphones.map((entry) => entry.choice.isAutomaticGainOn)).toEqual([true, false]);
      expect(microphones[1]?.choice.isBrowserNoiseSuppressionOn).toBe(true);
      expect(microphones[0]?.track.isStopped).toBe(true);
      expect(processors.map((processor) => processor.processing)).toEqual([
        { isNoiseSuppressorOn: false, equalizer: DEFAULT_VOICE_SETTINGS.equalizerDecibels },
      ]);
      expect(lastPeer().replacedTracks.at(-1)).toBe(processors[0]?.track);
      expect(joins()).toHaveLength(1);
    });

    it("applies the sliders to the running chain without opening the microphone again", async () => {
      const { session, connect, microphones, processors } = harness();
      session.updateSettings({ ...session.settings, isVoiceEnhancementOn: true });
      await connect();
      const custom = { bass: -4, mids: 2, treble: 6 };
      session.updateSettings({ ...session.settings, voiceEnhancementPreset: "custom", equalizerDecibels: custom });
      await flush();
      expect(microphones).toHaveLength(1);
      expect(processors[0]?.equalizer).toEqual(custom);
    });

    it("gates the processed track and keeps the device's on for the meter, but mutes both", async () => {
      const { session, connect, microphone, processors } = harness();
      session.updateSettings({ ...session.settings, isVoiceEnhancementOn: true, inputMode: "push-to-talk" });
      await connect();
      expect(processors[0]?.track.enabled).toBe(false);
      expect(microphone.track.enabled).toBe(true);
      await session.toggleMicrophone();
      expect(processors[0]?.track.enabled).toBe(false);
      // Off with it, so the browser's microphone indicator goes out while muted.
      expect(microphone.track.enabled).toBe(false);
      await session.toggleMicrophone();
      expect(microphone.track.enabled).toBe(true);
      session.toggleDeafened();
      expect(microphone.track.enabled).toBe(false);
    });

    it("plays the processed test microphone back while listening, and stops when the page closes", async () => {
      const { session, outputs, processors, noiseSuppressor } = harness();
      noiseSuppressor.problem = null;
      session.setMonitoring(true);
      await flush();
      expect(session.isMicrophoneTestRunning).toBe(true);
      expect(outputs.map((output) => output.track)).toEqual([processors[0]?.track]);
      session.updateSettings({ ...session.settings, inputVolumePercent: 150 });
      expect(outputs[0]?.gain).toBe(1.5);
      // Another processing reopens the test; listening follows the new track.
      session.updateSettings({ ...session.settings, noiseSuppression: "browser" });
      await flush();
      expect(session.isMonitoring).toBe(true);
      expect(outputs[0]?.isStopped).toBe(true);
      expect(outputs).toHaveLength(2);
      session.stopMicrophoneTest();
      expect(session.isMonitoring).toBe(false);
      expect(outputs[1]?.isStopped).toBe(true);
    });

    it("stops listening during a call when the call ends", async () => {
      const { session, connect, outputs, microphone } = harness();
      await connect();
      session.setMonitoring(true);
      const monitor = outputs.find((output) => output.track === (microphone.track as unknown as MediaStreamTrack));
      expect(monitor?.isStopped).toBe(false);
      session.leave();
      expect(monitor?.isStopped).toBe(true);
      expect(session.isMonitoring).toBe(false);
    });

    it("plays what is sent while listening in a call: input volume and push-to-talk included", async () => {
      const { session, connect, outputs, amplifiers } = harness();
      session.updateSettings({ ...session.settings, inputVolumePercent: 120, inputMode: "push-to-talk" });
      await connect();
      session.setMonitoring(true);
      const amplified = amplifiers[0]?.track as unknown as MediaStreamTrack;
      const monitor = outputs.find((output) => output.track === amplified);
      // The key is up: the sent track is gated, so you hear nothing, like the others.
      expect(amplifiers[0]?.track.enabled).toBe(false);
      expect(monitor?.gain).toBe(1);
    });

    it("frees the older microphone and its chain when processed test starts and switches overlap", async () => {
      const { session, microphones, noiseSuppressor, processors } = harness();
      noiseSuppressor.problem = null;
      session.updateSettings({ ...session.settings, isVoiceEnhancementOn: true });
      const first = session.startMicrophoneTest();
      session.stopMicrophoneTest();
      const second = session.startMicrophoneTest();
      await Promise.all([first, second]);
      session.updateSettings({ ...session.settings, inputDeviceId: "usb" });
      session.updateSettings({ ...session.settings, noiseSuppression: "browser" });
      await flush();
      expect(processors.length).toBeGreaterThan(1);
      const running = processors.filter((processor) => !processor.isStopped);
      const open = microphones.filter((entry) => !entry.track.isStopped);
      expect(running).toHaveLength(1);
      expect(open).toHaveLength(1);
      expect(running[0]?.input).toBe(open[0]?.track);
      session.stopMicrophoneTest();
      expect(processors.every((processor) => processor.isStopped)).toBe(true);
    });

    it("frees the older chain when a call's microphone switches twice quickly", async () => {
      const { session, connect, noiseSuppressor, processors, lastPeer } = harness();
      noiseSuppressor.problem = null;
      session.updateSettings({ ...session.settings, isVoiceEnhancementOn: true });
      await connect();
      session.updateSettings({ ...session.settings, inputDeviceId: "usb" });
      session.updateSettings({ ...session.settings, noiseSuppression: "browser" });
      await flush();
      // The faster switch wins whatever the order they finish in; every other chain is stopped.
      const running = processors.filter((processor) => !processor.isStopped);
      expect(processors.length).toBe(3);
      expect(running).toHaveLength(1);
      expect(running[0]?.processing.isNoiseSuppressorOn).toBe(false);
      expect(lastPeer().replacedTracks.at(-1)).toBe(running[0]?.track);
    });

    it("says why the microphone test could not start", async () => {
      const { session } = harness({ microphoneError: Object.assign(new Error("no"), { name: "NotAllowedError" }) });
      await session.startMicrophoneTest();
      expect(session.microphoneTestProblem).toBe("denied");
      expect(session.isMicrophoneTestRunning).toBe(false);
    });

    it("remembers the settings and each person's volume in this browser", () => {
      const storage = memoryStorage();
      const { session } = harness({ storage });
      session.updateSettings({ ...DEFAULT_VOICE_SETTINGS, inputMode: "push-to-talk", outputVolumePercent: 120 });
      session.setPersonVolume("7", 40);
      session.setPersonVolume("8", 100);
      expect(storage.values.has(VOICE_SETTINGS_STORAGE_KEY)).toBe(true);
      expect(JSON.parse(storage.values.get(PERSON_VOICE_SETTINGS_STORAGE_KEY) ?? "{}")).toEqual({
        "7": { volumePercent: 40, isLocallyMuted: false },
      });
      const { session: reloaded } = harness({ storage });
      expect(reloaded.settings.inputMode).toBe("push-to-talk");
      expect(reloaded.settings.outputVolumePercent).toBe(120);
      expect(reloaded.personSetting("7").volumePercent).toBe(40);
      expect(reloaded.personSetting("9").volumePercent).toBe(100);
    });
  });
});

/** The shared screen's sound line: after the voice lines, the camera line and its slots. */
const SCREEN_SOUND_INDEX = 1 + VOICE_RECEIVE_SLOTS + 1 + VIDEO_RECEIVE_SLOTS;

describe("VoiceSession screen sharing (ADR-0037)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("offers the camera line and 9 video slots with Opus and VP8 only, where the browser lets it choose", async () => {
    const { session, lastPeer } = harness({ canShowVideo: true });
    await session.join(CHANNEL);
    const peer = lastPeer();
    const cameraIndex = 1 + VOICE_RECEIVE_SLOTS;
    const video = peer.transceivers.slice(cameraIndex);
    expect(peer.transceivers).toHaveLength(cameraIndex + 1 + VIDEO_RECEIVE_SLOTS + 1 + SCREEN_SOUND_RECEIVE_SLOTS);
    expect(video).toEqual([
      { trackOrKind: "video", direction: "sendonly" },
      ...Array.from({ length: VIDEO_RECEIVE_SLOTS }, () => ({ trackOrKind: "video", direction: "recvonly" })),
      { trackOrKind: "audio", direction: "sendonly" },
      ...Array.from({ length: SCREEN_SOUND_RECEIVE_SLOTS }, () => ({ trackOrKind: "audio", direction: "recvonly" })),
    ]);
    expect(peer.sendEncodings.get(cameraIndex)?.map((encoding) => encoding.rid)).toEqual(["q", "l", "h"]);
    expect(peer.codecs.size).toBe(peer.transceivers.length);
    expect(peer.codecs.get(cameraIndex)).toEqual([VP8]);
    expect(peer.codecs.get(cameraIndex + 1)).toEqual([VP8, H264_CONSTRAINED_BASELINE]);

    const audioOnly = harness();
    await audioOnly.session.join(CHANNEL);
    expect(audioOnly.lastPeer().transceivers).toHaveLength(1 + VOICE_RECEIVE_SLOTS);
    expect(audioOnly.session.canShareScreen).toBe(false);
  });

  it("shows H.264 pictures only once its receive slots take H.264 (ADR-0052)", async () => {
    const { session } = harness({ canShowVideo: true });
    expect(session.canShowVideoIn("h264")).toBe(false);
    expect(session.canShowVideoIn(undefined)).toBe(true);
    await session.join(CHANNEL);
    expect(session.canShowVideoIn("h264")).toBe(true);
    expect(session.canShowVideoIn("vp8")).toBe(true);
    expect(session.canShowVideoIn(null)).toBe(true);
    expect(session.canShowVideoIn("av1" as VideoCodec)).toBe(false);

    const audioOnly = harness();
    await audioOnly.session.join(CHANNEL);
    expect(audioOnly.session.canShowVideoIn("h264")).toBe(false);
  });

  it("shares the chosen screen as a detailed picture and stops with the browser's button", async () => {
    const { session, frames, lastPeer, connect, screen } = harness({ canShowVideo: true });
    await connect();
    expect(session.canShareScreen).toBe(true);

    await session.startScreenShare();
    expect(session.isSharingScreen).toBe(true);
    expect(screen.track.contentHint).toBe("detail");
    expect(lastPeer().replacedTracks).toEqual([screen.track]);
    expect(lastPeer().replacedTracksAt(SCREEN_SOUND_INDEX)).toEqual([screen.sound]);
    expect(frames.at(-1)).toEqual({ op: "voice_state", d: { self_mute: false, self_deaf: false, self_stream: true } });

    screen.track.end();
    expect(session.isSharingScreen).toBe(false);
    expect(screen.track.isStopped).toBe(true);
    expect(screen.sound.isStopped).toBe(true);
    expect(lastPeer().replacedTracks.at(-1)).toBeNull();
    expect(lastPeer().replacedTracksAt(SCREEN_SOUND_INDEX).at(-1)).toBeNull();
    expect(frames.at(-1)).toEqual({ op: "voice_state", d: { self_mute: false, self_deaf: false } });
  });

  it("shares at the chosen quality, remembered, and changes it live", async () => {
    const storage = memoryStorage({ "mellow.screen-share-quality": "720p" });
    const { session, lastPeer, connect, screen } = harness({ canShowVideo: true, storage });
    expect(session.screenShareQuality).toBe("720p");
    await connect();
    expect(lastPeer().videoEncodings.at(-1)?.maxBitrate).toBe(2_500_000);
    await session.startScreenShare();

    session.setScreenShareQuality("1440p");
    await flush();
    expect(storage.values.get("mellow.screen-share-quality")).toBe("1440p");
    expect(screen.track.constraints?.width).toEqual({ max: 2_560 });
    expect(lastPeer().videoEncodings.at(-1)?.maxBitrate).toBe(8_000_000);
  });

  it("sends at a quality chosen before sharing", async () => {
    const { session, lastPeer, connect } = harness({ canShowVideo: true });
    await connect();
    session.setScreenShareQuality("1440p");
    await session.startScreenShare();
    await flush();
    expect(lastPeer().videoEncodings.at(-1)?.maxBitrate).toBe(8_000_000);
  });

  it("stops sharing and watching when moving to another channel", async () => {
    const { session, frames, lastPeer, connect, screen } = harness({ canShowVideo: true });
    await connect();
    await session.startScreenShare();
    session.watchStream("42");

    await session.join(OTHER_CHANNEL);
    await session.applyAnswer(OTHER_CHANNEL, session.currentOfferId, "answer");
    expect(session.isSharingScreen).toBe(false);
    expect(screen.track.isStopped).toBe(true);
    expect(session.watchedStreamUserId).toBeNull();
    expect(lastPeer().transceivers[1 + VOICE_RECEIVE_SLOTS]?.trackOrKind).toBe("video");
    const afterTheMove = frames.slice(frames.map((frame) => frame.op).lastIndexOf("voice_join"));
    expect(afterTheMove.some((frame) => frame.op === "voice_state" && frame.d.self_stream === true)).toBe(false);
  });

  it("keeps sharing through a reconnection, on the new connection, and says so again", async () => {
    const { session, frames, lastPeer, connect, screen } = harness({ canShowVideo: true });
    await connect();
    await session.startScreenShare();

    session.noteGatewayReady();
    await flush();
    expect(lastPeer().transceivers[1 + VOICE_RECEIVE_SLOTS]?.trackOrKind).toBe(screen.track);
    expect(lastPeer().transceivers[SCREEN_SOUND_INDEX]?.trackOrKind).toBe(screen.sound);
    await session.applyAnswer(CHANNEL, session.currentOfferId, "answer");
    expect(frames.at(-1)).toEqual({ op: "voice_state", d: { self_mute: false, self_deaf: false, self_stream: true } });
    expect(session.isSharingScreen).toBe(true);
  });

  it("stops and says why when the instance refuses the screen", async () => {
    const { session, connect, screen } = harness({ canShowVideo: true });
    await connect();
    await session.startScreenShare();
    session.refuseVideo(CHANNEL, "too_many_cameras");
    expect(session.isSharingScreen).toBe(false);
    expect(screen.track.isStopped).toBe(true);
    expect(session.screenShareProblem).toBe("too_many_cameras");
  });

  it("pauses unwatched layers, and stops when the instance stops relaying the screen", async () => {
    const { session, lastPeer, connect } = harness({ canShowVideo: true });
    await connect();
    await session.startScreenShare();

    session.applyVideoLayers(CHANNEL, ["q"]);
    await flush();
    expect(lastPeer().videoEncodings.map((encoding) => encoding.active)).toEqual([true, false, false]);
    // Right after starting, an empty list is the previous share's end.
    session.applyVideoLayers(CHANNEL, []);
    expect(session.isSharingScreen).toBe(true);

    await vi.advanceTimersByTimeAsync(3_000);
    session.applyVideoLayers(CHANNEL, []);
    expect(session.isSharingScreen).toBe(false);
    expect(session.screenShareProblem).toBe("stopped");
  });

  it("shows a watched screen once its slot and picture arrive, and asks for it again after a reconnection", async () => {
    const { session, frames, lastPeer, connect } = harness({ canShowVideo: true });
    await connect();
    const firstVideoSlot = String(1 + VOICE_RECEIVE_SLOTS + 1);

    session.watchStream("42");
    expect(frames.at(-1)).toEqual({ op: "voice_video_watch", d: { cameras: [{ user_id: "42", size: "large" }] } });
    lastPeer().receiveTrack(firstVideoSlot, "video");
    expect(session.videoTracks.size).toBe(0);
    session.assignSlot(CHANNEL, firstVideoSlot, "42");
    expect(session.videoTracks.get("42")).toEqual({ kind: "video" });

    session.noteGatewayReady();
    await flush();
    await session.applyAnswer(CHANNEL, session.currentOfferId, "answer");
    expect(frames.at(-1)).toEqual({ op: "voice_video_watch", d: { cameras: [{ user_id: "42", size: "large" }] } });
    session.watchStream(null);
    await vi.advanceTimersByTimeAsync(400);
    expect(frames.at(-1)).toEqual({ op: "voice_video_watch", d: { cameras: [] } });
    expect(session.videoTracks.size).toBe(0);
  });

  it("notes a watched picture the instance paused, until it resumes or a new media session starts", async () => {
    const { session, connect } = harness({ canShowVideo: true });
    await connect();
    session.noteVideoPaused(OTHER_CHANNEL, "42", true);
    expect(session.pausedVideoUserIds.has("42")).toBe(false);
    session.noteVideoPaused(CHANNEL, "42", true);
    expect(session.pausedVideoUserIds.has("42")).toBe(true);
    session.noteVideoPaused(CHANNEL, "42", false);
    expect(session.pausedVideoUserIds.has("42")).toBe(false);

    session.noteVideoPaused(CHANNEL, "42", true);
    session.noteGatewayReady();
    await flush();
    await session.applyAnswer(CHANNEL, session.currentOfferId, "answer");
    expect(session.pausedVideoUserIds.size).toBe(0);
  });
});

describe("VoiceSession cameras (ADR-0035)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("turns the camera on at the camera's bit rates, says so, and off again", async () => {
    const { session, frames, lastPeer, connect, cameras } = harness({ canShowVideo: true });
    await connect();
    expect(session.canUseCamera).toBe(true);

    await session.startCamera();
    await flush();
    const camera = cameras[0];
    expect(session.isCameraOn).toBe(true);
    expect(session.isCameraStarting).toBe(false);
    expect(camera?.track.contentHint).toBe("motion");
    expect(session.cameraTrack).toBe(camera?.track);
    expect(lastPeer().replacedTracks).toEqual([camera?.track]);
    expect(lastPeer().videoEncodings.map((encoding) => encoding.maxBitrate)).toEqual([150_000, 500_000, 1_500_000]);
    expect(frames.at(-1)).toEqual({ op: "voice_state", d: { self_mute: false, self_deaf: false, self_video: true } });

    session.stopCamera();
    expect(session.isCameraOn).toBe(false);
    expect(camera?.track.isStopped).toBe(true);
    expect(session.cameraTrack).toBeNull();
    expect(lastPeer().replacedTracks.at(-1)).toBeNull();
    expect(frames.at(-1)).toEqual({ op: "voice_state", d: { self_mute: false, self_deaf: false } });
  });

  it("says why a camera could not open", async () => {
    const { session, connect, cameraFailure } = harness({ canShowVideo: true });
    await connect();
    cameraFailure.error = Object.assign(new Error("busy"), { name: "NotReadableError" });
    await session.startCamera();
    expect(session.isCameraOn).toBe(false);
    expect(session.cameraProblem).toBe("in-use");
    expect(session.isCameraStarting).toBe(false);
  });

  it("frees a camera that opened after it was turned off, or after hanging up", async () => {
    const { session, connect, cameras, cameraGate } = harness({ canShowVideo: true });
    await connect();
    cameraGate.isHeld = true;
    const opening = session.startCamera();
    expect(session.isCameraStarting).toBe(true);
    session.stopCamera();
    expect(session.isCameraStarting).toBe(false);
    cameraGate.release();
    await opening;
    expect(session.isCameraOn).toBe(false);
    expect(cameras[0]?.track.isStopped).toBe(true);

    const secondOpening = session.startCamera();
    session.leave();
    cameraGate.release();
    await secondOpening;
    expect(cameras[1]?.track.isStopped).toBe(true);
  });

  it("replaces the screen with the camera and the camera with the screen, on the same sender", async () => {
    const { session, frames, lastPeer, connect, cameras, screen } = harness({ canShowVideo: true });
    await connect();
    await session.startScreenShare();
    await session.startCamera();
    await flush();
    expect(session.isSharingScreen).toBe(false);
    expect(screen.track.isStopped).toBe(true);
    expect(lastPeer().replacedTracks.at(-1)).toBe(cameras[0]?.track);
    expect(lastPeer().videoEncodings.at(-1)?.maxBitrate).toBe(1_500_000);
    expect(frames.at(-1)).toEqual({ op: "voice_state", d: { self_mute: false, self_deaf: false, self_video: true } });

    await session.startScreenShare();
    await flush();
    expect(session.isCameraOn).toBe(false);
    expect(cameras[0]?.track.isStopped).toBe(true);
    expect(lastPeer().replacedTracks.at(-1)).toBe(screen.track);
    expect(lastPeer().videoEncodings.at(-1)?.maxBitrate).toBe(5_000_000);
    expect(frames.at(-1)).toEqual({ op: "voice_state", d: { self_mute: false, self_deaf: false, self_stream: true } });
  });

  it("keeps the camera's bit rates when the screen's quality changes", async () => {
    const { session, lastPeer, connect } = harness({ canShowVideo: true });
    await connect();
    await session.startCamera();
    await flush();
    session.setScreenShareQuality("1440p");
    await flush();
    expect(lastPeer().videoEncodings.at(-1)?.maxBitrate).toBe(1_500_000);
  });

  it("keeps the camera through a reconnection and says so again; drops it when moving", async () => {
    const { session, frames, lastPeer, connect, cameras } = harness({ canShowVideo: true });
    await connect();
    await session.startCamera();
    session.noteGatewayReady();
    await flush();
    const cameraIndex = 1 + VOICE_RECEIVE_SLOTS;
    expect(lastPeer().transceivers[cameraIndex]?.trackOrKind).toBe(cameras[0]?.track);
    expect(lastPeer().sendEncodings.get(cameraIndex)?.at(-1)?.maxBitrate).toBe(1_500_000);
    await session.applyAnswer(CHANNEL, session.currentOfferId, "answer");
    expect(frames.at(-1)).toEqual({ op: "voice_state", d: { self_mute: false, self_deaf: false, self_video: true } });

    await session.join(OTHER_CHANNEL);
    expect(session.isCameraOn).toBe(false);
    expect(cameras[0]?.track.isStopped).toBe(true);
  });

  it("turns off and says why when the instance refuses or stops relaying the camera, or it is unplugged", async () => {
    const { session, connect, cameras } = harness({ canShowVideo: true });
    await connect();
    await session.startCamera();
    session.refuseVideo(CHANNEL, "missing_permissions");
    expect(session.isCameraOn).toBe(false);
    expect(session.cameraProblem).toBe("missing_permissions");

    await session.startCamera();
    session.applyVideoLayers(CHANNEL, []);
    expect(session.isCameraOn).toBe(true);
    await vi.advanceTimersByTimeAsync(3_000);
    session.applyVideoLayers(CHANNEL, []);
    expect(session.cameraProblem).toBe("stopped");

    await session.startCamera();
    cameras.at(-1)?.track.end();
    expect(session.isCameraOn).toBe(false);
    expect(session.cameraProblem).toBe("ended");
  });

  it("remembers the chosen camera and switches the one on to it", async () => {
    const storage = memoryStorage({ "mellow.camera-device": "cam-0" });
    const { session, lastPeer, connect, cameras } = harness({ canShowVideo: true, storage });
    expect(session.cameraDeviceId).toBe("cam-0");
    await connect();
    await session.startCamera();
    expect(cameras[0]?.deviceId).toBe("cam-0");

    await session.setCameraDevice("cam-1");
    await flush();
    expect(storage.values.get("mellow.camera-device")).toBe("cam-1");
    expect(cameras[1]?.deviceId).toBe("cam-1");
    expect(cameras[0]?.track.isStopped).toBe(true);
    expect(session.cameraTrack).toBe(cameras[1]?.track);
    expect(lastPeer().replacedTracks.at(-1)).toBe(cameras[1]?.track);
    expect(session.cameraDevices).toEqual([{ deviceId: "cam-1", label: "FaceTime HD Camera" }]);

    await session.setCameraDevice(null);
    expect(storage.values.get("mellow.camera-device")).toBe("");
    expect(harness({ storage }).session.cameraDeviceId).toBeNull();
  });

  it("previews the camera outside a call, follows the chosen camera, and frees it", async () => {
    const { session, cameras } = harness({ canShowVideo: true });
    await session.startCameraPreview();
    expect(session.cameraPreviewTrack).toBe(cameras[0]?.track);
    await session.setCameraDevice("cam-1");
    expect(cameras[0]?.track.isStopped).toBe(true);
    expect(session.cameraPreviewTrack).toBe(cameras[1]?.track);
    session.stopCameraPreview();
    expect(cameras[1]?.track.isStopped).toBe(true);
    expect(session.cameraPreviewTrack).toBeNull();
  });

  it("watches the screen large first, then the cameras shown, and sends a list only when it changes", async () => {
    const { session, frames, lastPeer, connect } = harness({ canShowVideo: true });
    await connect();
    session.watchCameras([
      { userId: "42", size: "medium" },
      { userId: "43", size: "medium" },
    ]);
    expect(frames.at(-1)).toEqual({
      op: "voice_video_watch",
      d: { cameras: [{ user_id: "42", size: "medium" }, { user_id: "43", size: "medium" }] },
    });
    const sent = frames.length;
    session.watchCameras([
      { userId: "42", size: "medium" },
      { userId: "43", size: "medium" },
    ]);
    expect(frames).toHaveLength(sent);

    session.watchStream("43");
    await vi.advanceTimersByTimeAsync(400);
    expect(frames.at(-1)).toEqual({
      op: "voice_video_watch",
      d: { cameras: [{ user_id: "43", size: "large" }, { user_id: "42", size: "medium" }] },
    });

    lastPeer().receiveTrack(FIRST_VIDEO_SLOT, "video");
    session.assignSlot(CHANNEL, FIRST_VIDEO_SLOT, "42");
    expect(session.videoTracks.get("42")).toEqual({ kind: "video" });
    session.watchCameras([]);
    expect(session.videoTracks.size).toBe(0);
  });

  it("opens the call view only during a call, and closes it when the call ends", async () => {
    const { session, connect } = harness({ canShowVideo: true });
    session.openCallView();
    expect(session.isCallViewOpen).toBe(false);

    await connect();
    session.openCallView();
    expect(session.isCallViewOpen).toBe(true);
    session.closeCallView();
    expect(session.isCallViewOpen).toBe(false);

    session.openCallView();
    session.leave();
    expect(session.isCallViewOpen).toBe(false);
  });
});

describe("VoiceSession cameras, after review", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  const watchLists = (frames: ClientFrame[]) => frames.filter((frame) => frame.op === "voice_video_watch");

  it("merges watch lists sent close together into the newest one", async () => {
    const { session, frames, connect } = harness({ canShowVideo: true });
    await connect();
    for (let speaker = 0; speaker < 20; speaker += 1) {
      session.watchCameras([{ userId: String(40 + speaker), size: "large" }]);
    }
    expect(watchLists(frames)).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(400);
    expect(watchLists(frames)).toHaveLength(2);
    expect(frames.at(-1)).toEqual({ op: "voice_video_watch", d: { cameras: [{ user_id: "59", size: "large" }] } });

    session.watchCameras([{ userId: "7", size: "large" }]);
    session.leave();
    await vi.advanceTimersByTimeAsync(400);
    expect(watchLists(frames)).toHaveLength(2);
  });

  it("sends 9 cameras at most, the watched screen first", async () => {
    const { session, frames, connect } = harness({ canShowVideo: true });
    await connect();
    session.watchStream("1");
    session.watchCameras(Array.from({ length: 12 }, (_, index) => ({ userId: String(100 + index), size: "small" as const })));
    await vi.advanceTimersByTimeAsync(400);
    const last = frames.at(-1);
    expect(last?.op === "voice_video_watch" && last.d.cameras).toHaveLength(VIDEO_RECEIVE_SLOTS);
    expect(last?.op === "voice_video_watch" && last.d.cameras[0]).toEqual({ user_id: "1", size: "large" });
  });

  it("forgets a person's previous video slot when the instance gives them another", async () => {
    const { session, lastPeer, connect } = harness({ canShowVideo: true });
    await connect();
    const secondVideoSlot = String(Number(FIRST_VIDEO_SLOT) + 1);
    session.watchCameras([{ userId: "42", size: "medium" }]);
    lastPeer().receiveTrack(FIRST_VIDEO_SLOT, "video");
    lastPeer().receiveTrack(secondVideoSlot, "video");
    session.assignSlot(CHANNEL, secondVideoSlot, "42");
    session.assignSlot(CHANNEL, FIRST_VIDEO_SLOT, "42");
    const firstTrack = session.videoTracks.get("42");
    session.assignSlot(CHANNEL, secondVideoSlot, "43");
    expect(session.videoTracks.get("42")).toBe(firstTrack);
    expect(session.videoTracks.size).toBe(1);
  });

  it("frees a camera that opened after moving to another channel", async () => {
    const { session, connect, cameras, cameraGate } = harness({ canShowVideo: true });
    await connect();
    cameraGate.isHeld = true;
    const opening = session.startCamera();
    await session.join(OTHER_CHANNEL);
    cameraGate.release();
    await opening;
    expect(session.isCameraOn).toBe(false);
    expect(cameras[0]?.track.isStopped).toBe(true);
  });

  it("opens the newly chosen camera when the choice changes while one is opening", async () => {
    const { session, connect, cameras, cameraGate } = harness({ canShowVideo: true });
    await connect();
    cameraGate.isHeld = true;
    const opening = session.startCamera();
    cameraGate.isHeld = false;
    await session.setCameraDevice("cam-1");
    cameraGate.release();
    await opening;
    await flush();
    expect(cameras[0]?.track.isStopped).toBe(true);
    expect(session.cameraTrack).toBe(cameras[1]?.track);
    expect(cameras[1]?.deviceId).toBe("cam-1");
  });

  it("sends a switched camera on the connection made while it opened", async () => {
    const { session, connect, cameras, cameraGate, lastPeer } = harness({ canShowVideo: true });
    await connect();
    await session.startCamera();
    cameraGate.isHeld = true;
    const switching = session.setCameraDevice("cam-1");
    session.noteGatewayReady();
    await flush();
    cameraGate.release();
    await switching;
    await flush();
    expect(session.isCameraOn).toBe(true);
    expect(session.cameraProblem).toBeNull();
    expect(lastPeer().replacedTracks.at(-1)).toBe(cameras[1]?.track);
  });

  it("frees a preview that opened after it was stopped, and a camera switch that lost to a stop", async () => {
    const { session, connect, cameras, cameraGate } = harness({ canShowVideo: true });
    cameraGate.isHeld = true;
    const previewing = session.startCameraPreview();
    session.stopCameraPreview();
    cameraGate.release();
    await previewing;
    expect(cameras[0]?.track.isStopped).toBe(true);
    expect(session.cameraPreviewTrack).toBeNull();

    cameraGate.isHeld = false;
    await connect();
    await session.startCamera();
    cameraGate.isHeld = true;
    const switching = session.setCameraDevice("cam-1");
    session.stopCamera();
    cameraGate.release();
    await switching;
    expect(session.isCameraOn).toBe(false);
    expect(cameras.at(-1)?.track.isStopped).toBe(true);
  });

  it("turns the screen off, not the camera, when the instance refuses the screen", async () => {
    const { session, connect, screen } = harness({ canShowVideo: true });
    await connect();
    await session.startScreenShare();
    session.refuseVideo(CHANNEL, "too_many_cameras");
    expect(screen.track.isStopped).toBe(true);
    expect(session.screenShareProblem).toBe("too_many_cameras");
    expect(session.cameraProblem).toBeNull();
  });
});

/** The first receive line of watched screens' sound, right after your own screen's sound line. */
const FIRST_STREAM_SOUND_SLOT = String(SCREEN_SOUND_INDEX + 1);
const FIRST_VIDEO_SLOT = String(1 + VOICE_RECEIVE_SLOTS + 1);

describe("VoiceSession, the share's sound (docs/design/web-stream-watching.md)", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("sends a chosen audio input as the screen's sound, remembered, and switches it live", async () => {
    const storage = memoryStorage();
    const { session, lastPeer, connect, screen, soundSources } = harness({ canShowVideo: true, storage });
    await connect();
    session.setScreenSoundDevice("monitor");
    expect(storage.values.get("mellow.screen-share-sound")).toBe("monitor");
    expect(soundSources).toHaveLength(0);

    await session.startScreenShare();
    expect(soundSources.map((source) => source.deviceId)).toEqual(["monitor"]);
    expect(lastPeer().replacedTracksAt(SCREEN_SOUND_INDEX).at(-1)).toBe(soundSources[0]?.track);
    expect(session.screenSoundNotice).toBeNull();
    expect(session.sharedSound).toBe("input");

    // Back to the picker's own sound: still captured, so no new picker.
    session.setScreenSoundDevice(null);
    await flush();
    expect(lastPeer().replacedTracksAt(SCREEN_SOUND_INDEX).at(-1)).toBe(screen.sound);
    expect(session.sharedSound).toBe("screen");
    expect(soundSources[0]?.track.isStopped).toBe(true);
    expect(storage.values.get("mellow.screen-share-sound")).toBe("");
    expect(harness({ storage }).session.screenSoundDeviceId).toBeNull();

    session.setScreenSoundDevice("stereo-mix");
    await flush();
    session.stopScreenShare();
    expect(session.sharedSound).toBeNull();
    expect(soundSources[1]?.track.isStopped).toBe(true);
    expect(lastPeer().replacedTracksAt(SCREEN_SOUND_INDEX).at(-1)).toBeNull();
  });

  it("keeps only the latest of two quick choices, and frees the other input", async () => {
    const { session, lastPeer, connect, soundSources } = harness({ canShowVideo: true });
    await connect();
    await session.startScreenShare();
    session.setScreenSoundDevice("first");
    session.setScreenSoundDevice("second");
    await flush();
    expect(soundSources.map((source) => [source.deviceId, source.track.isStopped])).toEqual([
      ["first", true],
      ["second", false],
    ]);
    expect(lastPeer().replacedTracksAt(SCREEN_SOUND_INDEX).at(-1)).toBe(soundSources[1]?.track);
  });

  it("says once when a share starts without sound, and when the chosen input cannot open", async () => {
    const { session, lastPeer, connect, unpluggedDeviceIds, soundSources } = harness({ canShowVideo: true, screenHasSound: false });
    await connect();
    await session.startScreenShare();
    expect(session.screenSoundNotice).toBe("no-sound");
    expect(session.sharedSound).toBe("none");
    expect(lastPeer().replacedTracksAt(SCREEN_SOUND_INDEX).at(-1)).toBeNull();

    session.setScreenSoundDevice("monitor");
    await flush();
    expect(session.screenSoundNotice).toBeNull();
    // Choosing no sound again during the share is the person's own doing: not said again.
    session.setScreenSoundDevice(null);
    await flush();
    expect(session.screenSoundNotice).toBeNull();
    expect(soundSources[0]?.track.isStopped).toBe(true);

    unpluggedDeviceIds.add("gone");
    session.setScreenSoundDevice("gone");
    await flush();
    expect(session.screenSoundNotice).toBe("source-unavailable");
    session.dismissScreenSoundNotice();
    expect(session.screenSoundNotice).toBeNull();

    session.setScreenSoundDevice("gone");
    await flush();
    session.stopScreenShare();
    expect(session.screenSoundNotice).toBeNull();
  });

  it("falls back to the screen's own sound when the chosen input is unplugged mid-share", async () => {
    const { session, lastPeer, connect, screen, soundSources, unpluggedDeviceIds } = harness({ canShowVideo: true });
    await connect();
    session.setScreenSoundDevice("usb");
    await session.startScreenShare();
    unpluggedDeviceIds.add("usb");
    soundSources[0]?.track.end();
    await flush();
    expect(session.screenSoundNotice).toBe("source-unavailable");
    expect(lastPeer().replacedTracksAt(SCREEN_SOUND_INDEX).at(-1)).toBe(screen.sound);
  });

  it("keeps the chosen input through a reconnection, and stops it when the call ends", async () => {
    const { session, lastPeer, connect, soundSources } = harness({ canShowVideo: true });
    await connect();
    session.setScreenSoundDevice("monitor");
    await session.startScreenShare();

    session.noteGatewayReady();
    await flush();
    expect(lastPeer().transceivers[SCREEN_SOUND_INDEX]?.trackOrKind).toBe(soundSources[0]?.track);

    session.leave();
    expect(soundSources[0]?.track.isStopped).toBe(true);
  });

  it("lists the inputs that can carry the share's sound, the system's sound first", async () => {
    const { session, devices } = harness({ canShowVideo: true });
    devices.list = [
      { kind: "audioinput", deviceId: "default", label: "Default" },
      { kind: "audioinput", deviceId: "mic", label: "Built-in Microphone" },
      { kind: "audioinput", deviceId: "monitor", label: "Monitor of Built-in Audio Analog Stereo" },
      { kind: "audiooutput", deviceId: "speakers", label: "Speakers" },
    ];
    await session.refreshScreenSoundDevices();
    expect(session.screenSoundDevices.map((device) => device.deviceId)).toEqual(["monitor", "mic"]);
  });

  it("plays a watched screen's sound at its own volume and mute, remembered per sharer, apart from their voice", async () => {
    const storage = memoryStorage();
    const { session, lastPeer, connect, outputs } = harness({ canShowVideo: true, storage });
    await connect();
    session.watchStream("42");
    lastPeer().receiveTrack(FIRST_STREAM_SOUND_SLOT, "audio");
    session.assignSlot(CHANNEL, FIRST_STREAM_SOUND_SLOT, "42");
    const output = outputs.at(-1);
    session.setPersonVolume("42", 50);
    expect(output?.gain).toBe(1);

    session.setStreamVolume("42", 150);
    expect(output?.gain).toBe(1.5);
    session.toggleStreamMuted("42");
    expect(output?.gain).toBe(0);
    expect(JSON.parse(storage.values.get("mellow.stream-sound-settings") ?? "{}")).toEqual({
      "42": { volumePercent: 150, isLocallyMuted: true },
    });
    expect(harness({ storage }).session.streamSoundSetting("42")).toEqual({ volumePercent: 150, isLocallyMuted: true });
    session.watchStream(null);
  });

  it("says whether the watched screen has sound: no sound slot means none, quiet passages do not", async () => {
    const { session, lastPeer, connect, meter, meters } = harness({ canShowVideo: true });
    await connect();
    session.watchStream("42");
    lastPeer().receiveTrack(FIRST_VIDEO_SLOT, "video");
    session.assignSlot(CHANNEL, FIRST_VIDEO_SLOT, "42");
    await vi.advanceTimersByTimeAsync(1_000);
    expect(session.watchedStreamSound).toBe("listening");
    // The instance gives the sound a slot at its first packet only: none came.
    await vi.advanceTimersByTimeAsync(5_000);
    expect(session.watchedStreamSound).toBe("silent");

    lastPeer().receiveTrack(FIRST_STREAM_SOUND_SLOT, "audio");
    session.assignSlot(CHANNEL, FIRST_STREAM_SOUND_SLOT, "42");
    await vi.advanceTimersByTimeAsync(500);
    // A slot proves a sound track: not silent, though nothing was heard yet.
    expect(session.watchedStreamSound).toBe("listening");
    meter.level = 0.2;
    await vi.advanceTimersByTimeAsync(500);
    expect(session.watchedStreamSound).toBe("sound");
    // A silent scene keeps it.
    meter.level = 0;
    await vi.advanceTimersByTimeAsync(30_000);
    expect(session.watchedStreamSound).toBe("sound");

    const streamMeter = meters.at(-1);
    session.watchStream(null);
    expect(streamMeter?.isStopped).toBe(true);
    expect(session.watchedStreamSound).toBe("listening");
  });

  it("starts waiting again after deafen, when the instance relayed no sound", async () => {
    const { session, lastPeer, connect } = harness({ canShowVideo: true });
    await connect();
    session.watchStream("42");
    lastPeer().receiveTrack(FIRST_VIDEO_SLOT, "video");
    session.assignSlot(CHANNEL, FIRST_VIDEO_SLOT, "42");
    session.toggleDeafened();
    await vi.advanceTimersByTimeAsync(6_000);
    expect(session.watchedStreamSound).toBe("listening");
    session.toggleDeafened();
    await vi.advanceTimersByTimeAsync(500);
    expect(session.watchedStreamSound).toBe("listening");
    await vi.advanceTimersByTimeAsync(5_000);
    expect(session.watchedStreamSound).toBe("silent");
  });

  it("stops the stream's meter when leaving the call or moving to another channel", async () => {
    for (const ending of ["leave", "move"] as const) {
      const { session, lastPeer, connect, meters } = harness({ canShowVideo: true });
      await connect();
      session.watchStream("42");
      lastPeer().receiveTrack(FIRST_STREAM_SOUND_SLOT, "audio");
      session.assignSlot(CHANNEL, FIRST_STREAM_SOUND_SLOT, "42");
      await vi.advanceTimersByTimeAsync(500);
      const streamMeter = meters.at(-1);
      expect(streamMeter?.isStopped).toBe(false);
      if (ending === "leave") {
        session.leave();
      } else {
        await session.join(OTHER_CHANNEL);
      }
      expect(streamMeter?.isStopped).toBe(true);
      await vi.advanceTimersByTimeAsync(1_000);
      expect(meters.at(-1)).toBe(streamMeter);
    }
  });

  it("never changes a voice's gain with a stream volume", async () => {
    const { session, lastPeer, connect, outputs } = harness({ canShowVideo: true });
    await connect();
    lastPeer().receiveTrack("1", "audio");
    session.assignSlot(CHANNEL, "1", "42");
    const voice = outputs.at(-1);
    session.setStreamVolume("42", 30);
    session.toggleStreamMuted("42");
    expect(voice?.gain).toBe(1);
  });

  it("frees an input that opens after the share stopped, without sending it", async () => {
    const { session, lastPeer, connect, soundSources, soundSourceGate } = harness({ canShowVideo: true });
    await connect();
    await session.startScreenShare();
    soundSourceGate.isHeld = true;
    session.setScreenSoundDevice("monitor");
    await flush();
    const sentBefore = lastPeer().replacedTracksAt(SCREEN_SOUND_INDEX).length;
    session.stopScreenShare();
    const sentAfterStop = lastPeer().replacedTracksAt(SCREEN_SOUND_INDEX).length;
    soundSourceGate.release();
    await flush();
    expect(soundSources[0]?.track.isStopped).toBe(true);
    expect(sentAfterStop).toBe(sentBefore + 1);
    expect(lastPeer().replacedTracksAt(SCREEN_SOUND_INDEX)).toHaveLength(sentAfterStop);
    expect(lastPeer().replacedTracksAt(SCREEN_SOUND_INDEX).at(-1)).toBeNull();
  });

  it("does not claim an input it could not send", async () => {
    const { session, lastPeer, connect, soundSources } = harness({ canShowVideo: true });
    await connect();
    await session.startScreenShare();
    lastPeer().failingSenderIndexes.add(SCREEN_SOUND_INDEX);
    session.setScreenSoundDevice("monitor");
    await flush();
    expect(soundSources[0]?.track.isStopped).toBe(true);
    expect(session.sharedSound).toBe("none");
    expect(session.screenSoundNotice).toBe("source-unavailable");
  });

  it("forgets a remembered input that is unplugged, and shares the picker's sound without a warning", async () => {
    const storage = memoryStorage({ "mellow.screen-share-sound": "usb-gone" });
    const { session, connect, devices, soundSources, lastPeer, screen } = harness({ canShowVideo: true, storage });
    devices.list = [
      { kind: "audioinput", deviceId: "mic", label: "Built-in Microphone" },
      { kind: "audioinput", deviceId: "monitor", label: "Monitor of Built-in Audio" },
    ];
    await connect();
    await session.startScreenShare();
    expect(soundSources).toHaveLength(0);
    expect(session.screenSoundNotice).toBeNull();
    expect(session.sharedSound).toBe("screen");
    expect(lastPeer().replacedTracksAt(SCREEN_SOUND_INDEX).at(-1)).toBe(screen.sound);
    expect(session.screenSoundDeviceId).toBeNull();
    expect(storage.values.get("mellow.screen-share-sound")).toBe("");
  });

  it("leaves the voice's microphone out, and says when a muted microphone is still heard in the share", async () => {
    const { session, connect, devices } = harness({ canShowVideo: true });
    devices.list = [
      { kind: "audioinput", deviceId: "mic", label: "Built-in Microphone" },
      { kind: "audioinput", deviceId: "interface", label: "USB Audio Interface" },
      { kind: "audioinput", deviceId: "monitor", label: "Monitor of Built-in Audio" },
    ];
    await connect();
    await session.refreshScreenSoundDevices();
    expect(session.screenSoundDevices.map((device) => device.deviceId)).toEqual(["monitor", "interface"]);

    session.setScreenSoundDevice("interface");
    await session.startScreenShare();
    expect(session.isMutedMicrophoneHeardInShare).toBe(false);
    await session.toggleMicrophone();
    expect(session.isMutedMicrophoneHeardInShare).toBe(true);
    session.setScreenSoundDevice("monitor");
    await flush();
    expect(session.isMutedMicrophoneHeardInShare).toBe(false);
  });
});
