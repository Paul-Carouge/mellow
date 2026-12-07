// Mellow's notification sound: a short rising melody, design/sounds/notification.opus (DESIGN.md
// 2.11), with two soft sine notes a fifth apart while the file loads or if the browser cannot read
// it. Browsers start audio only after a gesture on the page, so the context is created on the first
// one and reused.

import notificationUrl from "../../../design/sounds/notification.opus?url";

/** The two notes (A5, then E6) and their timing, in seconds: short, quiet, no attack click. */
const NOTES: readonly { frequency: number; start: number }[] = [
  { frequency: 880, start: 0 },
  { frequency: 1318.5, start: 0.11 },
];
const NOTE_LENGTH_SECONDS = 0.42;
const PEAK_GAIN = 0.07;
const ATTACK_SECONDS = 0.012;
/** Silent gain an exponential ramp can reach (it cannot reach zero). */
const SILENT_GAIN = 0.0001;

let context: AudioContext | null = null;
/** The voice settings' output, where the browser lets a context choose one (Chromium only today). */
let outputDeviceId: string | null = null;

type RoutableAudioContext = AudioContext & { setSinkId?: (deviceId: string) => Promise<void> };

function routeContext(): void {
  // `setSinkId` on AudioContext is not in TypeScript's DOM types yet: feature-detected here.
  const routable: RoutableAudioContext | null = context;
  routable?.setSinkId?.(outputDeviceId ?? "").catch((error: unknown) => console.warn("couldn't route sounds to the chosen output", error));
}

/** Sounds play where voices do, as on Discord; `null` is the system's default output. */
export function routeChimeSoundTo(deviceId: string | null): void {
  if (deviceId !== outputDeviceId) {
    outputDeviceId = deviceId;
    routeContext();
  }
}

/** Called from a gesture: creates (or resumes) the audio context the chime will play through. */
export async function prepareChimeSound(): Promise<void> {
  if (typeof AudioContext === "undefined") {
    return;
  }
  if (context === null) {
    context = new AudioContext();
    if (outputDeviceId !== null) {
      routeContext();
    }
  }
  if (context.state === "suspended") {
    try {
      await context.resume();
    } catch (error) {
      console.warn("couldn't start audio", error);
    }
  }
  // Ready before the first message arrives.
  if (context.state === "running") {
    decodeChime(context);
  }
}

/**
 * The shared context once a gesture allowed audio, else `null`: soundboard sounds play through it,
 * so they reach the same output as the chime and the voices.
 */
export function runningAudioContext(): AudioContext | null {
  return context !== null && context.state === "running" ? context : null;
}

/** The chime's file, decoded once per context; `null` once the browser could not read it. */
let decodedChime: { context: AudioContext; buffer: AudioBuffer | null } | null = null;

function decodeChime(running: AudioContext): void {
  if (decodedChime?.context === running) {
    return;
  }
  decodedChime = { context: running, buffer: null };
  const decoding = decodedChime;
  fetch(notificationUrl)
    .then((response) => response.arrayBuffer())
    .then((bytes) => running.decodeAudioData(bytes))
    .then((buffer) => (decoding.buffer = buffer))
    .catch((error: unknown) => console.warn("couldn't decode the notification sound", error));
}

/** Plays the chime if audio was allowed by an earlier gesture; silent otherwise. */
export function playChimeSound(): void {
  if (context === null || context.state !== "running") {
    return;
  }
  decodeChime(context);
  const buffer = decodedChime?.buffer ?? null;
  if (buffer === null) {
    playNotes(NOTES, NOTE_LENGTH_SECONDS, PEAK_GAIN);
    return;
  }
  const source = context.createBufferSource();
  source.buffer = buffer;
  source.connect(context.destination);
  source.start();
}

/**
 * Soft sine notes through the shared context (voice cues use it too): each starts at its offset,
 * rises without a click and fades over `noteLengthSeconds`. Silent until a gesture allowed audio.
 */
export function playNotes(
  notes: readonly { frequency: number; start: number }[],
  noteLengthSeconds: number,
  peakGain: number,
): void {
  if (context === null || context.state !== "running") {
    return;
  }
  const startsAt = context.currentTime;
  for (const note of notes) {
    const oscillator = context.createOscillator();
    const envelope = context.createGain();
    oscillator.type = "sine";
    oscillator.frequency.value = note.frequency;
    const noteStart = startsAt + note.start;
    envelope.gain.setValueAtTime(SILENT_GAIN, noteStart);
    envelope.gain.exponentialRampToValueAtTime(peakGain, noteStart + ATTACK_SECONDS);
    envelope.gain.exponentialRampToValueAtTime(SILENT_GAIN, noteStart + noteLengthSeconds);
    oscillator.connect(envelope).connect(context.destination);
    oscillator.start(noteStart);
    oscillator.stop(noteStart + noteLengthSeconds);
  }
}
