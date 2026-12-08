// The browser side of `VoicePorts`: WebRTC, the microphone, playback, devices, the level meter and
// the processing chain. Thin on purpose: the rules live in `voice-session.svelte.ts` and
// `voice-processing.ts`, tested with fakes. RNNoise runs in an AudioWorklet loaded from this origin
// (`script-src 'self'`, not a worker) and compiles its WebAssembly under `'wasm-unsafe-eval'` (ADR-0031).

import rnnoiseWasmUrl from "@sapphi-red/web-noise-suppressor/rnnoise.wasm?url";
import rnnoiseSimdWasmUrl from "@sapphi-red/web-noise-suppressor/rnnoise_simd.wasm?url";
import rnnoiseWorkletUrl from "@sapphi-red/web-noise-suppressor/rnnoiseWorklet.js?url";

import { type CameraDevice, cameraConstraints, camerasOf } from "./camera";
import { browserStorage } from "./reactions";
import {
  type MicrophoneChoice,
  type MicrophoneProcessing,
  NOISE_SUPPRESSOR_SAMPLE_RATE_HERTZ,
  NOISE_SUPPRESSOR_SILENCE_LIMIT_MILLISECONDS,
  type NoiseSuppressorProblem,
  type ProcessingStage,
  microphoneConstraintsOf,
  processingStagesOf,
  silentNoiseSuppressorMilliseconds,
} from "./voice-processing";
import type { AudioDevice, EqualizerBand } from "./voice-settings";
import {
  type CodecPreferences,
  isLinuxDesktop,
  preferredCodecs,
  screenCaptureOptions,
  type ScreenShareQuality,
  soundSourceConstraints,
} from "./screen-share";
import type { AudioOutput, InputAmplifier, LevelMeter, MicrophoneProcessor, VoicePorts } from "./voice-session.svelte";

const ANALYSER_FFT_SIZE = 512;
/** Four looks a second: a dead RNNoise is caught within about a second (background tabs: later). */
const NOISE_SUPPRESSOR_WATCH_INTERVAL_MILLISECONDS = 250;

function createPeerConnection(): RTCPeerConnection | null {
  if (typeof RTCPeerConnection === "undefined") {
    return null;
  }
  // No STUN or TURN: the instance is ICE-lite with its public address, and the browser dials it (ADR-0030).
  return new RTCPeerConnection({ bundlePolicy: "max-bundle", rtcpMuxPolicy: "require" });
}

function requestScreen(quality: ScreenShareQuality): Promise<MediaStream> {
  if (!navigator.mediaDevices?.getDisplayMedia) {
    return Promise.reject(new TypeError("navigator.mediaDevices.getDisplayMedia is unavailable"));
  }
  return navigator.mediaDevices.getDisplayMedia(screenCaptureOptions(quality));
}

function requestCamera(deviceId: string | null): Promise<MediaStream> {
  if (!navigator.mediaDevices?.getUserMedia) {
    return Promise.reject(new TypeError("navigator.mediaDevices is unavailable"));
  }
  return navigator.mediaDevices.getUserMedia(cameraConstraints(deviceId));
}

async function listCameras(): Promise<readonly CameraDevice[]> {
  if (!navigator.mediaDevices?.enumerateDevices) {
    return [];
  }
  return camerasOf(await navigator.mediaDevices.enumerateDevices());
}

function requestSoundSource(deviceId: string): Promise<MediaStream> {
  if (!navigator.mediaDevices?.getUserMedia) {
    return Promise.reject(new TypeError("navigator.mediaDevices is unavailable"));
  }
  return navigator.mediaDevices.getUserMedia(soundSourceConstraints(deviceId));
}

/** `navigator.userAgentData` is Chromium's only, and not in TypeScript's DOM types yet. */
type NavigatorWithUserAgentData = Navigator & { readonly userAgentData?: { readonly platform: string } };

/**
 * What the advice for a share without sound depends on: Chromium's platform (`null` in Firefox and
 * Safari, whose picker shares no sound) and whether this is a Linux desktop.
 */
export function screenSoundPlatform(): { readonly chromiumPlatform: string | null; readonly isLinux: boolean } {
  if (typeof navigator === "undefined") {
    return { chromiumPlatform: null, isLinux: false };
  }
  const chromiumPlatform = (navigator as NavigatorWithUserAgentData).userAgentData?.platform ?? null;
  return { chromiumPlatform, isLinux: isLinuxDesktop(chromiumPlatform ?? navigator.userAgent) };
}

function codecPreferences(): CodecPreferences | null {
  const canChooseCodecs =
    typeof RTCRtpTransceiver !== "undefined" &&
    "setCodecPreferences" in RTCRtpTransceiver.prototype &&
    typeof RTCRtpReceiver !== "undefined";
  if (!canChooseCodecs) {
    return null;
  }
  return preferredCodecs(
    RTCRtpReceiver.getCapabilities("audio")?.codecs ?? [],
    RTCRtpReceiver.getCapabilities("video")?.codecs ?? [],
  );
}

function requestMicrophone(choice: MicrophoneChoice): Promise<MediaStream> {
  // Absent outside a secure context: reported as "unavailable".
  if (!navigator.mediaDevices?.getUserMedia) {
    return Promise.reject(new TypeError("navigator.mediaDevices is unavailable"));
  }
  return navigator.mediaDevices.getUserMedia({ audio: microphoneConstraintsOf(choice), video: false });
}

/** Where RNNoise can run at all; the settings say so before anything is loaded. */
export const CAN_SUPPRESS_NOISE_IN_PAGE =
  typeof AudioWorkletNode !== "undefined" && typeof WebAssembly !== "undefined" && typeof AudioContext !== "undefined";

/** RNNoise's binary, fetched once per page; forgotten on failure so a later microphone tries again. */
let noiseSuppressorBinary: Promise<ArrayBuffer> | null = null;

async function loadNoiseSuppressorBinary(): Promise<ArrayBuffer> {
  // Imported here, not at the top: the package defines its node class by extending
  // `AudioWorkletNode`, which would throw on load in a browser without it.
  const { loadRnnoise } = await import("@sapphi-red/web-noise-suppressor");
  const binary = await loadRnnoise({ url: rnnoiseWasmUrl, simdUrl: rnnoiseSimdWasmUrl });
  // The worklet compiles it under this page's policy; compiling it here first finds a refusal
  // before the microphone is opened without the browser's own suppression.
  await WebAssembly.compile(binary);
  return binary;
}

async function prepareNoiseSuppressor(): Promise<NoiseSuppressorProblem | null> {
  if (!CAN_SUPPRESS_NOISE_IN_PAGE) {
    return "unsupported";
  }
  noiseSuppressorBinary ??= loadNoiseSuppressorBinary();
  try {
    await noiseSuppressorBinary;
    return null;
  } catch (error) {
    console.warn("couldn't load the noise suppressor", error);
    noiseSuppressorBinary = null;
    return "failed";
  }
}

async function createStageNode(
  context: AudioContext,
  stage: ProcessingStage,
  bands: Map<EqualizerBand, BiquadFilterNode>,
): Promise<AudioNode> {
  switch (stage.kind) {
    case "noise-suppressor": {
      if (noiseSuppressorBinary === null) {
        throw new Error("the noise suppressor was not prepared");
      }
      const [{ RnnoiseWorkletNode }, wasmBinary] = await Promise.all([
        import("@sapphi-red/web-noise-suppressor"),
        noiseSuppressorBinary,
        context.audioWorklet.addModule(rnnoiseWorkletUrl),
      ]);
      return new RnnoiseWorkletNode(context, { wasmBinary, maxChannels: 1 });
    }
    case "filter": {
      const filter = context.createBiquadFilter();
      filter.type = stage.type;
      filter.frequency.value = stage.frequencyHertz;
      filter.Q.value = stage.quality;
      filter.gain.value = stage.gainDecibels;
      if (stage.band !== "rumble") {
        bands.set(stage.band, filter);
      }
      return filter;
    }
    case "dynamics": {
      const compressor = context.createDynamicsCompressor();
      compressor.threshold.value = stage.thresholdDecibels;
      compressor.knee.value = stage.kneeDecibels;
      compressor.ratio.value = stage.ratio;
      compressor.attack.value = stage.attackSeconds;
      compressor.release.value = stage.releaseSeconds;
      return compressor;
    }
  }
}

/**
 * Calls `onFailure` once if RNNoise's worklet fails, or gives exact silence while `source` is
 * heard; returns how to stop watching.
 */
function watchNoiseSuppressor(source: AudioNode, suppressor: AudioNode, onFailure: () => void): () => void {
  const input = source.context.createAnalyser();
  const output = source.context.createAnalyser();
  source.connect(input);
  suppressor.connect(output);
  const inputSamples = new Float32Array(input.fftSize);
  const outputSamples = new Float32Array(output.fftSize);
  let silentMilliseconds = 0;
  let timer: ReturnType<typeof setInterval> | null = null;
  const stop = () => {
    if (timer !== null) {
      clearInterval(timer);
      timer = null;
    }
    suppressor.removeEventListener("processorerror", fail);
    input.disconnect();
    output.disconnect();
  };
  function fail() {
    stop();
    onFailure();
  }
  timer = setInterval(() => {
    input.getFloatTimeDomainData(inputSamples);
    output.getFloatTimeDomainData(outputSamples);
    silentMilliseconds = silentNoiseSuppressorMilliseconds(
      silentMilliseconds,
      inputSamples,
      outputSamples,
      NOISE_SUPPRESSOR_WATCH_INTERVAL_MILLISECONDS,
    );
    if (silentMilliseconds >= NOISE_SUPPRESSOR_SILENCE_LIMIT_MILLISECONDS) {
      fail();
    }
  }, NOISE_SUPPRESSOR_WATCH_INTERVAL_MILLISECONDS);
  suppressor.addEventListener("processorerror", fail);
  return stop;
}

/** One stage's nodes: where the stage before connects, and what feeds the stage after. */
interface StageNodes {
  readonly input: AudioNode;
  readonly output: AudioNode;
  readonly nodes: readonly AudioNode[];
}

/**
 * RNNoise mixed with its own input, delayed to line up with it, so it takes off at most the
 * stage's limit (ADR-0031, docs/voice-quality-bench.md "Iteration 2").
 */
export function limitNoiseSuppressor(
  context: BaseAudioContext,
  suppressor: AudioNode,
  stage: Extract<ProcessingStage, { kind: "noise-suppressor" }>,
): StageNodes {
  const input = context.createGain();
  const delay = context.createDelay(stage.dryDelaySeconds);
  delay.delayTime.value = stage.dryDelaySeconds;
  const dry = context.createGain();
  dry.gain.value = stage.dryGain;
  const wet = context.createGain();
  wet.gain.value = stage.wetGain;
  const output = context.createGain();
  input.connect(suppressor).connect(wet).connect(output);
  input.connect(delay).connect(dry).connect(output);
  return { input, output, nodes: [input, suppressor, wet, delay, dry, output] };
}

type ResumableAudioContext = Pick<AudioContext, "state" | "resume" | "addEventListener" | "removeEventListener">;
type PageVisibility = Pick<Document, "visibilityState" | "addEventListener" | "removeEventListener">;

/**
 * iOS suspends a page's audio in the background and during a phone call (an "interrupted" context,
 * a paused element) and never restarts it: the microphone would send silence and the voices stay
 * quiet once the reader is back. `resume` runs when the page shows again, or at the next touch
 * where the browser wants one, while `isStalled`. Returns what stops watching.
 */
function resumeAfterBackground(isStalled: () => boolean, resume: () => Promise<unknown>, page: PageVisibility): () => void {
  const resumeIfStalled = () => {
    if (isStalled() && page.visibilityState === "visible") {
      resume().catch((error: unknown) => console.warn("couldn't resume audio after the background", error));
    }
  };
  page.addEventListener("visibilitychange", resumeIfStalled);
  page.addEventListener("pointerdown", resumeIfStalled, true);
  return () => {
    page.removeEventListener("visibilitychange", resumeIfStalled);
    page.removeEventListener("pointerdown", resumeIfStalled, true);
  };
}

/** Also resumes a context suspended while the page shows. */
export function keepAudioContextRunning(context: ResumableAudioContext, page: PageVisibility = document): () => void {
  const isStalled = () => context.state !== "running" && context.state !== "closed";
  const resume = () => context.resume();
  const stopWatchingPage = resumeAfterBackground(isStalled, resume, page);
  const resumeIfStalled = () => {
    if (isStalled() && page.visibilityState === "visible") {
      resume().catch((error: unknown) => console.warn("couldn't resume audio after the background", error));
    }
  };
  context.addEventListener("statechange", resumeIfStalled);
  return () => {
    stopWatchingPage();
    context.removeEventListener("statechange", resumeIfStalled);
  };
}

/**
 * The chain in an AudioContext of its own, into a track of its own. RNNoise needs 48 kHz; Firefox
 * refuses a microphone at another rate, which rejects here and falls back to the browser's filter.
 */
async function processMicrophone(
  track: MediaStreamTrack,
  processing: MicrophoneProcessing,
  onFailure: () => void,
): Promise<MicrophoneProcessor | null> {
  if (typeof AudioContext === "undefined") {
    return null;
  }
  const context = new AudioContext(processing.isNoiseSuppressorOn ? { sampleRate: NOISE_SUPPRESSOR_SAMPLE_RATE_HERTZ } : {});
  let stopWatching = () => {};
  const stopKeepingRunning = keepAudioContextRunning(context);
  try {
    const bands = new Map<EqualizerBand, BiquadFilterNode>();
    const source = context.createMediaStreamSource(new MediaStream([track]));
    const nodes: AudioNode[] = [source];
    let last: AudioNode = source;
    for (const stage of processingStagesOf(processing)) {
      const node = await createStageNode(context, stage, bands);
      let stageNodes: StageNodes = { input: node, output: node, nodes: [node] };
      if (stage.kind === "noise-suppressor") {
        // Watched alone: the dry path would hide a dead worklet.
        stopWatching = watchNoiseSuppressor(source, node, onFailure);
        stageNodes = limitNoiseSuppressor(context, node, stage);
      }
      last.connect(stageNodes.input);
      last = stageNodes.output;
      nodes.push(...stageNodes.nodes);
    }
    const destination = context.createMediaStreamDestination();
    destination.channelCount = 1;
    last.connect(destination);
    nodes.push(destination);
    const processedTrack = destination.stream.getAudioTracks()[0];
    if (!processedTrack) {
      throw new Error("the processing graph gave no track");
    }
    if (context.state === "suspended") {
      // Not awaited: without the page's activation it would wait for the next click.
      context.resume().catch((error: unknown) => console.warn("couldn't start the microphone processing", error));
    }
    return {
      track: processedTrack,
      setEqualizer: (equalizer) => {
        for (const [band, filter] of bands) {
          filter.gain.value = equalizer[band];
        }
      },
      stop: () => {
        stopWatching();
        stopKeepingRunning();
        processedTrack.stop();
        for (const node of nodes) {
          node.disconnect();
        }
        // Closing the context frees RNNoise's WebAssembly memory with its worklet. The node's own
        // `destroy()` would not: the package's processor never starts its port, so it never hears it.
        context.close().catch((error: unknown) => console.warn("couldn't close the microphone processing", error));
      },
    };
  } catch (error) {
    stopWatching();
    stopKeepingRunning();
    context.close().catch((closeError: unknown) => console.warn("couldn't close the microphone processing", closeError));
    throw error;
  }
}

/** Where the browser lets a page choose its output (not Safari). */
export const CAN_CHOOSE_OUTPUT_DEVICE = typeof HTMLMediaElement !== "undefined" && "setSinkId" in HTMLMediaElement.prototype;

function routeTo(element: HTMLMediaElement, deviceId: string | null): void {
  if (!CAN_CHOOSE_OUTPUT_DEVICE) {
    return;
  }
  // An unplugged device rejects: the session notices through `devicechange` and goes back to default.
  element.setSinkId(deviceId ?? "").catch((error: unknown) => console.warn("couldn't route a voice to the chosen output", error));
}

/**
 * Voices above 100 % go through one shared Web Audio graph, played by one element routed like the
 * others. Counted by the voices using it: the last one to leave closes it, so nothing keeps the
 * output device after a call.
 */
let amplifiedPlayback: {
  context: AudioContext;
  destination: MediaStreamAudioDestinationNode;
  element: HTMLAudioElement;
  voiceCount: number;
  stopKeepingRunning: () => void;
} | null = null;

function useAmplifiedPlayback(deviceId: string | null) {
  if (amplifiedPlayback === null) {
    const context = new AudioContext();
    const destination = context.createMediaStreamDestination();
    const element = new Audio();
    element.srcObject = destination.stream;
    element.play().catch((error: unknown) => console.warn("couldn't play amplified voices", error));
    const stopKeepingContextRunning = keepAudioContextRunning(context);
    const stopKeepingElementPlaying = resumeAfterBackground(() => element.paused, () => element.play(), document);
    const stopKeepingRunning = () => {
      stopKeepingContextRunning();
      stopKeepingElementPlaying();
    };
    amplifiedPlayback = { context, destination, element, voiceCount: 0, stopKeepingRunning };
  }
  amplifiedPlayback.voiceCount += 1;
  if (amplifiedPlayback.context.state === "suspended") {
    amplifiedPlayback.context.resume().catch((error: unknown) => console.warn("couldn't start amplified voices", error));
  }
  routeTo(amplifiedPlayback.element, deviceId);
  return amplifiedPlayback;
}

function leaveAmplifiedPlayback(): void {
  if (amplifiedPlayback === null) {
    return;
  }
  amplifiedPlayback.voiceCount -= 1;
  if (amplifiedPlayback.voiceCount > 0) {
    return;
  }
  const { context, element, stopKeepingRunning } = amplifiedPlayback;
  amplifiedPlayback = null;
  stopKeepingRunning();
  element.pause();
  element.srcObject = null;
  context.close().catch((error: unknown) => console.warn("couldn't close the amplified voices", error));
}

/**
 * One receive slot's voice. Up to 100 % it plays through its own `<audio>` element, as in 16.2:
 * browsers only play remote WebRTC audio through a media element, and Chrome's echo cancellation
 * hears what plays there. Above 100 % the element goes quiet and a `GainNode` takes over (the
 * element stays attached, which Chrome needs to feed remote audio into Web Audio).
 */
function playTrack(track: MediaStreamTrack): AudioOutput {
  const stream = new MediaStream([track]);
  const audio = new Audio();
  audio.autoplay = true;
  audio.srcObject = stream;
  audio.play().catch((error: unknown) => console.warn("couldn't play a voice", error));
  const stopKeepingPlaying = resumeAfterBackground(() => audio.paused && audio.srcObject !== null, () => audio.play(), document);
  let deviceId: string | null = null;
  let amplified: { source: MediaStreamAudioSourceNode; gain: GainNode } | null = null;
  const stopAmplifying = () => {
    if (amplified !== null) {
      amplified.source.disconnect();
      amplified.gain.disconnect();
      amplified = null;
      leaveAmplifiedPlayback();
    }
  };
  return {
    setGain: (gain) => {
      if (gain <= 1 || typeof AudioContext === "undefined") {
        stopAmplifying();
        audio.muted = gain === 0;
        audio.volume = Math.min(1, gain);
        return;
      }
      if (amplified === null) {
        const graph = useAmplifiedPlayback(deviceId);
        const source = graph.context.createMediaStreamSource(stream);
        const gainNode = graph.context.createGain();
        source.connect(gainNode).connect(graph.destination);
        amplified = { source, gain: gainNode };
      }
      amplified.gain.gain.value = gain;
      audio.muted = true;
    },
    setOutputDevice: (nextDeviceId) => {
      deviceId = nextDeviceId;
      routeTo(audio, deviceId);
      if (amplifiedPlayback !== null) {
        routeTo(amplifiedPlayback.element, deviceId);
      }
    },
    stop: () => {
      stopKeepingPlaying();
      stopAmplifying();
      audio.pause();
      audio.srcObject = null;
    },
  };
}

/** The meter reads a copy of the track: the session disables the sent one to gate it. */
function meterLevel(track: MediaStreamTrack): LevelMeter | null {
  if (typeof AudioContext === "undefined") {
    return null;
  }
  const copy = track.clone();
  const context = new AudioContext();
  // Made from a timer, not a click: the page's earlier clicks usually let it start. A context that
  // stays suspended reads silence, which callers take as "not known", never as "no sound".
  context.resume().catch((error: unknown) => console.warn("couldn't start the level meter", error));
  const analyser = context.createAnalyser();
  analyser.fftSize = ANALYSER_FFT_SIZE;
  context.createMediaStreamSource(new MediaStream([copy])).connect(analyser);
  // A gate set by hand reads this level: a meter left suspended would keep the microphone shut.
  const stopKeepingRunning = keepAudioContextRunning(context);
  const samples = new Float32Array(analyser.fftSize);
  return {
    level: () => {
      analyser.getFloatTimeDomainData(samples);
      let sumOfSquares = 0;
      for (const sample of samples) {
        sumOfSquares += sample * sample;
      }
      return Math.sqrt(sumOfSquares / samples.length);
    },
    stop: () => {
      stopKeepingRunning();
      copy.stop();
      context.close().catch((error: unknown) => console.warn("couldn't close the level meter", error));
    },
  };
}

/** Input volume other than 100 %: the microphone through a `GainNode` into a track of its own. */
function amplify(track: MediaStreamTrack, gain: number): InputAmplifier | null {
  if (typeof AudioContext === "undefined") {
    return null;
  }
  const context = new AudioContext();
  const gainNode = context.createGain();
  gainNode.gain.value = gain;
  const destination = context.createMediaStreamDestination();
  context.createMediaStreamSource(new MediaStream([track])).connect(gainNode).connect(destination);
  const amplifiedTrack = destination.stream.getAudioTracks()[0];
  if (!amplifiedTrack) {
    void context.close();
    return null;
  }
  const stopKeepingRunning = keepAudioContextRunning(context);
  return {
    track: amplifiedTrack,
    setGain: (nextGain) => {
      gainNode.gain.value = nextGain;
    },
    stop: () => {
      stopKeepingRunning();
      amplifiedTrack.stop();
      context.close().catch((error: unknown) => console.warn("couldn't close the input amplifier", error));
    },
  };
}

export async function listAudioDevices(): Promise<readonly AudioDevice[]> {
  if (!navigator.mediaDevices?.enumerateDevices) {
    return [];
  }
  const devices = await navigator.mediaDevices.enumerateDevices();
  return devices.flatMap((device) =>
    device.kind === "audioinput" || device.kind === "audiooutput"
      ? [{ kind: device.kind, deviceId: device.deviceId, label: device.label }]
      : [],
  );
}

export function watchAudioDevices(onChange: () => void): () => void {
  const mediaDevices = navigator.mediaDevices;
  if (!mediaDevices) {
    return () => {};
  }
  mediaDevices.addEventListener("devicechange", onChange);
  return () => mediaDevices.removeEventListener("devicechange", onChange);
}

export const BROWSER_VOICE_PORTS: Omit<VoicePorts, "sendFrame"> = {
  createPeerConnection,
  requestMicrophone,
  prepareNoiseSuppressor,
  processMicrophone,
  playTrack,
  meterLevel,
  amplify,
  listDevices: listAudioDevices,
  requestScreen,
  requestCamera,
  listCameras,
  requestSoundSource,
  codecPreferences,
  watchDevices: watchAudioDevices,
  storage: browserStorage,
};
