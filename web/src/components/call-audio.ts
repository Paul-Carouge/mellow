// The sounds of private calls (ADR-0062, DESIGN.md §5.6.3), through the chime's shared Web Audio
// context, so they reach the output chosen for voices and stay silent until a gesture on the page
// allowed audio: the owner's ringtone looped while a call rings, the caller's waiting tone (a short
// melody every 4 s, design/sounds/ringback.opus), and a short cue for a call that rings someone
// already in a call. Mirrors `mellow-desktop`'s `calls/sounds.rs`.

import ringbackUrl from "../../../design/sounds/ringback.opus?url";
import { playNotes, runningAudioContext } from "./chime-sound";

/** Stops a sound that loops; calling it twice is harmless. */
export type StopSound = () => void;

/** How often the waiting melody starts again (`RINGBACK_CYCLE_MILLISECONDS` in the client core). */
const RINGBACK_CYCLE_SECONDS = 4;
/** The waiting tone's level before the output volume: clearly heard, under the ringtone. */
const RINGBACK_GAIN = 0.8;
/** The ringtone's level before the output volume: heard from the next room, just under clipping. */
const RINGTONE_GAIN = 0.8;
/** Two soft notes a third apart, lower than the chime: "another call" without a ring. */
const CALL_WAITING_NOTES: readonly { frequency: number; start: number }[] = [
  { frequency: 659.25, start: 0 },
  { frequency: 523.25, start: 0.16 },
];
const CALL_WAITING_NOTE_SECONDS = 0.3;
const CALL_WAITING_GAIN = 0.05;
/** A ringtone the browser cannot read rings with those notes, this often. */
const FALLBACK_RING_INTERVAL_MILLISECONDS = 2_000;

/** Decoded once per file and context: the ringtone may ring many times in a session. */
const decodedRingtones = new WeakMap<AudioContext, Map<string, Promise<AudioBuffer>>>();

function decodeRingtone(context: AudioContext, url: string): Promise<AudioBuffer> {
  let byUrl = decodedRingtones.get(context);
  if (!byUrl) {
    byUrl = new Map();
    decodedRingtones.set(context, byUrl);
  }
  let decoding = byUrl.get(url);
  if (!decoding) {
    decoding = fetch(url)
      .then((response) => {
        if (!response.ok) {
          throw new Error(`the ringtone answered ${response.status}`);
        }
        return response.arrayBuffer();
      })
      .then((bytes) => context.decodeAudioData(bytes));
    // A failure is not kept: the next call tries again.
    decoding.catch(() => byUrl.delete(url));
    byUrl.set(url, decoding);
  }
  return decoding;
}

/**
 * Loops the ringtone at `volume` (0 to 2, the output volume) until stopped. `null` when audio is
 * not allowed yet (no gesture on the page): the caller tries again once it is. A ringtone that
 * cannot be read (a browser without Ogg Opus) rings with the call-waiting notes instead.
 */
export function startRingtone(url: string, volume: number): StopSound | null {
  const context = runningAudioContext();
  if (context === null) {
    return null;
  }
  let isStopped = false;
  let source: AudioBufferSourceNode | null = null;
  let fallbackTimer: ReturnType<typeof setInterval> | null = null;
  const output = context.createGain();
  output.gain.value = RINGTONE_GAIN * volume;
  output.connect(context.destination);
  decodeRingtone(context, url)
    .then((buffer) => {
      if (isStopped) {
        return;
      }
      source = context.createBufferSource();
      source.buffer = buffer;
      source.loop = true;
      source.connect(output);
      source.start();
    })
    .catch((error: unknown) => {
      console.warn("couldn't play the ringtone; ringing with notes instead", error);
      if (isStopped) {
        return;
      }
      playCallWaitingCue();
      fallbackTimer = setInterval(playCallWaitingCue, FALLBACK_RING_INTERVAL_MILLISECONDS);
    });
  return () => {
    if (isStopped) {
      return;
    }
    isStopped = true;
    source?.stop();
    source?.disconnect();
    output.disconnect();
    if (fallbackTimer !== null) {
      clearInterval(fallbackTimer);
    }
  };
}

/**
 * The caller's waiting tone until stopped: the melody, then silence, every `RINGBACK_CYCLE_SECONDS`,
 * as one looping buffer so a throttled background tab never leaves a gap. `null` while audio is
 * not allowed yet. A melody the browser cannot read waits with the call-waiting notes instead.
 */
export function startRingback(volume: number): StopSound | null {
  const context = runningAudioContext();
  if (context === null) {
    return null;
  }
  let isStopped = false;
  let source: AudioBufferSourceNode | null = null;
  let fallbackTimer: ReturnType<typeof setInterval> | null = null;
  const output = context.createGain();
  output.gain.value = RINGBACK_GAIN * volume;
  output.connect(context.destination);
  decodeRingtone(context, ringbackUrl)
    .then((melody) => {
      if (isStopped) {
        return;
      }
      const cycle = context.createBuffer(
        1,
        Math.max(melody.length + 1, Math.round(RINGBACK_CYCLE_SECONDS * melody.sampleRate)),
        melody.sampleRate,
      );
      cycle.copyToChannel(melody.getChannelData(0), 0);
      source = context.createBufferSource();
      source.buffer = cycle;
      source.loop = true;
      source.connect(output);
      source.start();
    })
    .catch((error: unknown) => {
      console.warn("couldn't play the waiting tone; waiting with notes instead", error);
      if (isStopped) {
        return;
      }
      playCallWaitingCue();
      fallbackTimer = setInterval(playCallWaitingCue, RINGBACK_CYCLE_SECONDS * 1000);
    });
  return () => {
    if (isStopped) {
      return;
    }
    isStopped = true;
    source?.stop();
    source?.disconnect();
    output.disconnect();
    if (fallbackTimer !== null) {
      clearInterval(fallbackTimer);
    }
  };
}

/** Once, for a call ringing someone already in a call or a voice channel. Silent without a gesture. */
export function playCallWaitingCue(): void {
  playNotes(CALL_WAITING_NOTES, CALL_WAITING_NOTE_SECONDS, CALL_WAITING_GAIN);
}
