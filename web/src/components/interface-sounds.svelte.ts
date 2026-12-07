// Plays the interface's sounds (lib/interface-sounds.ts) through the shared audio context, where
// the chime and the voices play: decoded once on first use, varied in pitch, kept from buzzing.
// Silent until a gesture allowed audio (the shell prepares the context on the first one). On by
// default; User settings, Notifications, "Interface sounds" turns them off in this browser.

import {
  INTERFACE_SOUNDS_OFF_STORAGE_KEY,
  INTERFACE_SOUND_URLS,
  type InterfaceSound,
  pitchOfPlay,
  shortestRepeatMilliseconds,
  variantOfPlay,
} from "../lib/interface-sounds";
import { browserStorage } from "../lib/reactions";
import { runningAudioContext } from "./chime-sound";

const choice = $state({ isOff: readIsOff() });
const decodedByUrl = new Map<string, Promise<AudioBuffer | null>>();
const lastPlays = new Map<InterfaceSound, { count: number; at: number }>();

function readIsOff(): boolean {
  try {
    return browserStorage()?.getItem(INTERFACE_SOUNDS_OFF_STORAGE_KEY) === "true";
  } catch {
    return false;
  }
}

export function areInterfaceSoundsOff(): boolean {
  return choice.isOff;
}

export function setInterfaceSoundsOff(isOff: boolean): void {
  choice.isOff = isOff;
  try {
    const storage = browserStorage();
    if (isOff) {
      storage?.setItem(INTERFACE_SOUNDS_OFF_STORAGE_KEY, "true");
    } else {
      storage?.removeItem(INTERFACE_SOUNDS_OFF_STORAGE_KEY);
    }
  } catch (error) {
    console.warn("couldn't remember the interface sounds choice", error);
  }
}

function decoded(context: AudioContext, url: string): Promise<AudioBuffer | null> {
  let buffer = decodedByUrl.get(url);
  if (buffer === undefined) {
    buffer = fetch(url)
      .then((response) => response.arrayBuffer())
      .then((bytes) => context.decodeAudioData(bytes))
      .catch((error: unknown) => {
        console.warn("couldn't decode an interface sound", error);
        return null;
      });
    decodedByUrl.set(url, buffer);
  }
  return buffer;
}

/** Plays `sound` unless interface sounds are off, audio is not allowed yet, or it just played. */
export function playInterfaceSound(sound: InterfaceSound): void {
  const context = runningAudioContext();
  if (choice.isOff || context === null) {
    return;
  }
  const now = performance.now();
  const last = lastPlays.get(sound);
  if (last !== undefined && now - last.at < shortestRepeatMilliseconds(sound)) {
    return;
  }
  const count = last === undefined ? 0 : last.count + 1;
  lastPlays.set(sound, { count, at: now });
  const url = INTERFACE_SOUND_URLS[sound][variantOfPlay(sound, count)];
  if (url === undefined) {
    return;
  }
  void decoded(context, url).then((buffer) => {
    if (buffer === null) {
      return;
    }
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.playbackRate.value = pitchOfPlay(count);
    source.connect(context.destination);
    source.start();
  });
}
