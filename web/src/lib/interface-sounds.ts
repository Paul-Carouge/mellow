// The interface's own sounds (DESIGN.md 2.11): a soft click when a button is pressed, a pop when a
// message leaves, a rise when a menu or dialog opens. The Ogg Opus files live in design/sounds/
// (from "Cute & Cozy UI SFX Pack" by Case Portman Audio and, for the keys, "400 Sounds Pack",
// trimmed and levelled); Vite hashes and caches them for good. Mirrors `mellow_client_core::interface_sounds`, so both clients sound the
// same.
import attachUrl from "../../../design/sounds/ui-attach.opus?no-inline";
import closeUrl from "../../../design/sounds/ui-close.opus?no-inline";
import deleteUrl from "../../../design/sounds/ui-delete.opus?no-inline";
import errorUrl from "../../../design/sounds/ui-error.opus?no-inline";
import navigateUrl from "../../../design/sounds/ui-navigate.opus?no-inline";
import openUrl from "../../../design/sounds/ui-open.opus?no-inline";
import press1Url from "../../../design/sounds/ui-press-1.opus?no-inline";
import press2Url from "../../../design/sounds/ui-press-2.opus?no-inline";
import reactUrl from "../../../design/sounds/ui-react.opus?no-inline";
import sendUrl from "../../../design/sounds/ui-send.opus?no-inline";
import shareStartUrl from "../../../design/sounds/ui-share-start.opus?no-inline";
import shareStopUrl from "../../../design/sounds/ui-share-stop.opus?no-inline";
import switchOffUrl from "../../../design/sounds/ui-switch-off.opus?no-inline";
import switchOnUrl from "../../../design/sounds/ui-switch-on.opus?no-inline";
import type1Url from "../../../design/sounds/ui-type-1.opus?no-inline";
import type2Url from "../../../design/sounds/ui-type-2.opus?no-inline";
import type3Url from "../../../design/sounds/ui-type-3.opus?no-inline";

export type InterfaceSound =
  | "press"
  | "switchOn"
  | "switchOff"
  | "open"
  | "close"
  | "send"
  | "attach"
  | "type"
  | "delete"
  | "react"
  | "navigate"
  | "error"
  | "shareStart"
  | "shareStop";

/** Each sound's files: several for a sound heard often, so a run of presses never repeats one. */
export const INTERFACE_SOUND_URLS: Readonly<Record<InterfaceSound, readonly string[]>> = {
  press: [press1Url, press2Url],
  switchOn: [switchOnUrl],
  switchOff: [switchOffUrl],
  open: [openUrl],
  close: [closeUrl],
  send: [sendUrl],
  attach: [attachUrl],
  type: [type1Url, type2Url, type3Url],
  delete: [deleteUrl],
  react: [reactUrl],
  navigate: [navigateUrl],
  error: [errorUrl],
  shareStart: [shareStartUrl],
  shareStop: [shareStopUrl],
};

/** The shortest time between two plays of a sound: a burst of presses stays one sound, not a buzz. */
export function shortestRepeatMilliseconds(sound: InterfaceSound): number {
  switch (sound) {
    case "type":
    case "delete":
      // Fast typing (about 12 keys a second) still ticks on most keys.
      return 35;
    case "press":
    case "navigate":
    case "react":
      return 60;
    case "error":
    case "shareStart":
    case "shareStop":
      return 250;
    default:
      return 90;
  }
}

/** How far each play's pitch moves at most, as a fraction (±4 %): the same click never sounds mechanical. */
export const PITCH_VARIATION = 0.04;

/** The playback rate of play number `count`: a golden-ratio walk, spread out and never the same twice in a row. */
export function pitchOfPlay(count: number): number {
  const position = ((count * 0.61803398875) % 1) * 2 - 1;
  return 1 + position * PITCH_VARIATION;
}

/** Which file play number `count` uses: they take turns. */
export function variantOfPlay(sound: InterfaceSound, count: number): number {
  return count % Math.max(1, INTERFACE_SOUND_URLS[sound].length);
}

/** Where this browser remembers that interface sounds are off (on by default). */
export const INTERFACE_SOUNDS_OFF_STORAGE_KEY = "mellow.interface-sounds-off";
/** Where it remembers the groups turned off one by one, comma-separated (the desktop's format). */
export const INTERFACE_SOUNDS_MUTED_STORAGE_KEY = "mellow.interface-sounds-muted";

/** Where it remembers the interface sounds' volume, a whole percentage (the desktop's format). */
export const INTERFACE_SOUNDS_VOLUME_STORAGE_KEY = "mellow.interface-sounds-volume";
/** The volume when nothing was chosen: as the sounds were recorded. */
export const DEFAULT_INTERFACE_SOUND_VOLUME_PERCENT = 100;
/** Settings, Sounds moves the volume by this much. */
export const INTERFACE_SOUND_VOLUME_STEP_PERCENT = 5;

/** The volume as stored read back (`interface_sound_volume_of_text`): a whole percentage up to 100, else the default. */
export function interfaceSoundVolumeOfText(text: string | null): number {
  const trimmed = text?.trim() ?? "";
  if (!/^\d+$/.test(trimmed)) {
    return DEFAULT_INTERFACE_SOUND_VOLUME_PERCENT;
  }
  return Math.min(100, Number(trimmed));
}

/** What the sounds are multiplied by (`interface_sound_gain`): the square, as loudness is heard that way. */
export function interfaceSoundGain(volumePercent: number): number {
  const fraction = Math.min(100, Math.max(0, volumePercent)) / 100;
  return fraction * fraction;
}

/** A row of Settings, Sounds: the sounds a person turns off together. Keys as the desktop stores them. */
export type InterfaceSoundGroup =
  | "clicks"
  | "typing"
  | "send"
  | "attach"
  | "reactions"
  | "navigation"
  | "menus"
  | "switches"
  | "errors"
  | "screen-share";

/** In the settings' order: the most frequent first. */
export const INTERFACE_SOUND_GROUPS: readonly InterfaceSoundGroup[] = [
  "clicks",
  "typing",
  "send",
  "attach",
  "reactions",
  "navigation",
  "menus",
  "switches",
  "errors",
  "screen-share",
];

const GROUP_OF_SOUND: Readonly<Record<InterfaceSound, InterfaceSoundGroup>> = {
  press: "clicks",
  switchOn: "switches",
  switchOff: "switches",
  open: "menus",
  close: "menus",
  send: "send",
  attach: "attach",
  type: "typing",
  delete: "typing",
  react: "reactions",
  navigate: "navigation",
  error: "errors",
  shareStart: "screen-share",
  shareStop: "screen-share",
};

/** The group of `sound`. */
export function groupOfSound(sound: InterfaceSound): InterfaceSoundGroup {
  return GROUP_OF_SOUND[sound];
}

/** The sound the settings play to let you hear a group. */
export const SAMPLE_OF_GROUP: Readonly<Record<InterfaceSoundGroup, InterfaceSound>> = {
  clicks: "press",
  typing: "type",
  send: "send",
  attach: "attach",
  reactions: "react",
  navigation: "navigate",
  menus: "open",
  switches: "switchOn",
  errors: "error",
  "screen-share": "shareStart",
};

/** Muted groups as stored: their keys, comma-separated, in the settings' order. */
export function mutedGroupsAsText(muted: ReadonlySet<InterfaceSoundGroup>): string {
  return INTERFACE_SOUND_GROUPS.filter((group) => muted.has(group)).join(",");
}

/** Muted groups read back; unknown names (a newer client's) are skipped. */
export function mutedGroupsOfText(text: string | null): Set<InterfaceSoundGroup> {
  const keys = new Set((text ?? "").split(",").map((key) => key.trim()));
  return new Set(INTERFACE_SOUND_GROUPS.filter((group) => keys.has(group)));
}

/** The sound of an edit in a text field: deletions (Backspace, Delete, cut) sound apart from keys. */
export function typingSound(inputType: string): InterfaceSound {
  return inputType.startsWith("delete") ? "delete" : "type";
}
