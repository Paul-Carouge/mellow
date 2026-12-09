// Plays the interface's sounds (lib/interface-sounds.ts) through the shared audio context, where
// the chime and the voices play: decoded once on first use, varied in pitch, kept from buzzing.
// Silent until a gesture allowed audio (the shell prepares the context on the first one). On by
// default; User settings, Sounds turns them all off, or one group at a time, in this browser.

import {
  DEFAULT_INTERFACE_SOUND_VOLUME_PERCENT,
  INTERFACE_SOUNDS_MUTED_STORAGE_KEY,
  INTERFACE_SOUNDS_OFF_STORAGE_KEY,
  INTERFACE_SOUNDS_VOLUME_STORAGE_KEY,
  INTERFACE_SOUND_URLS,
  type InterfaceSound,
  type InterfaceSoundGroup,
  groupOfSound,
  interfaceSoundGain,
  interfaceSoundVolumeOfText,
  mutedGroupsAsText,
  mutedGroupsOfText,
  pitchOfPlay,
  shortestRepeatMilliseconds,
  variantOfPlay,
} from "../lib/interface-sounds";
import { browserStorage } from "../lib/reactions";
import { runningAudioContext } from "./chime-sound";

const choice = $state({ isOff: readIsOff(), muted: readMutedGroups(), volumePercent: readVolumePercent() });
const decodedByUrl = new Map<string, Promise<AudioBuffer | null>>();
const lastPlays = new Map<InterfaceSound, { count: number; at: number }>();

function readIsOff(): boolean {
  try {
    return browserStorage()?.getItem(INTERFACE_SOUNDS_OFF_STORAGE_KEY) === "true";
  } catch {
    return false;
  }
}

function readMutedGroups(): Set<InterfaceSoundGroup> {
  try {
    return mutedGroupsOfText(browserStorage()?.getItem(INTERFACE_SOUNDS_MUTED_STORAGE_KEY) ?? null);
  } catch {
    return new Set();
  }
}

function readVolumePercent(): number {
  try {
    return interfaceSoundVolumeOfText(browserStorage()?.getItem(INTERFACE_SOUNDS_VOLUME_STORAGE_KEY) ?? null);
  } catch {
    return DEFAULT_INTERFACE_SOUND_VOLUME_PERCENT;
  }
}

export function interfaceSoundVolumePercent(): number {
  return choice.volumePercent;
}

export function setInterfaceSoundVolumePercent(volumePercent: number): void {
  choice.volumePercent = interfaceSoundVolumeOfText(String(Math.round(volumePercent)));
  try {
    const storage = browserStorage();
    if (choice.volumePercent === DEFAULT_INTERFACE_SOUND_VOLUME_PERCENT) {
      storage?.removeItem(INTERFACE_SOUNDS_VOLUME_STORAGE_KEY);
    } else {
      storage?.setItem(INTERFACE_SOUNDS_VOLUME_STORAGE_KEY, String(choice.volumePercent));
    }
  } catch (error) {
    console.warn("couldn't remember the interface sounds volume", error);
  }
}

export function isInterfaceSoundGroupOn(group: InterfaceSoundGroup): boolean {
  return !choice.muted.has(group);
}

export function setInterfaceSoundGroupOn(group: InterfaceSoundGroup, isOn: boolean): void {
  const muted = new Set(choice.muted);
  if (isOn) {
    muted.delete(group);
  } else {
    muted.add(group);
  }
  choice.muted = muted;
  try {
    const storage = browserStorage();
    if (muted.size === 0) {
      storage?.removeItem(INTERFACE_SOUNDS_MUTED_STORAGE_KEY);
    } else {
      storage?.setItem(INTERFACE_SOUNDS_MUTED_STORAGE_KEY, mutedGroupsAsText(muted));
    }
  } catch (error) {
    console.warn("couldn't remember the interface sounds choice", error);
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

/** How long a browser without idle callbacks (Safari) waits before warming the sounds. */
const WARM_SOUNDS_FALLBACK_DELAY_MILLISECONDS = 2_000;

/**
 * The sounds are files of their own, kept out of the startup code: once the page is idle they are
 * fetched into the HTTP cache (hashed, cached for good), so the first press still sounds at once.
 */
export function warmInterfaceSounds(): void {
  if (choice.isOff) {
    return;
  }
  const warm = () => {
    for (const url of new Set(Object.values(INTERFACE_SOUND_URLS).flat())) {
      fetch(url, { priority: "low" }).catch(() => {
        // Fetched again when first played.
      });
    }
  };
  if (typeof requestIdleCallback === "function") {
    requestIdleCallback(warm);
  } else {
    setTimeout(warm, WARM_SOUNDS_FALLBACK_DELAY_MILLISECONDS);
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

function playBuffer(context: AudioContext, url: string, rate: number): void {
  void decoded(context, url).then((buffer) => {
    if (buffer === null) {
      return;
    }
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.playbackRate.value = rate;
    const gain = context.createGain();
    gain.gain.value = interfaceSoundGain(choice.volumePercent);
    source.connect(gain).connect(context.destination);
    source.start();
  });
}

/** Plays `sound` whatever the settings say: Settings, Sounds lets you hear a group before choosing. */
export function previewInterfaceSound(sound: InterfaceSound): void {
  const context = runningAudioContext();
  const url = INTERFACE_SOUND_URLS[sound][0];
  if (context !== null && url !== undefined) {
    playBuffer(context, url, 1);
  }
}

/** Plays `sound` unless interface sounds or its group are off, audio is not allowed yet, or it just played. */
export function playInterfaceSound(sound: InterfaceSound): void {
  const context = runningAudioContext();
  if (choice.isOff || choice.muted.has(groupOfSound(sound)) || context === null) {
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
  playBuffer(context, url, pitchOfPlay(count));
}
