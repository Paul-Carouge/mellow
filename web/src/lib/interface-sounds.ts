// The interface's own sounds (DESIGN.md 2.11): a soft click when a button is pressed, a pop when a
// message leaves, a rise when a menu or dialog opens. The Ogg Opus files live in design/sounds/
// (from "Cute & Cozy UI SFX Pack" by Case Portman Audio, trimmed and levelled); Vite hashes and
// caches them for good. Mirrors `mellow_client_core::interface_sounds`, so both clients sound the
// same.
import closeUrl from "../../../design/sounds/ui-close.opus?url";
import errorUrl from "../../../design/sounds/ui-error.opus?url";
import navigateUrl from "../../../design/sounds/ui-navigate.opus?url";
import openUrl from "../../../design/sounds/ui-open.opus?url";
import press1Url from "../../../design/sounds/ui-press-1.opus?url";
import press2Url from "../../../design/sounds/ui-press-2.opus?url";
import reactUrl from "../../../design/sounds/ui-react.opus?url";
import sendUrl from "../../../design/sounds/ui-send.opus?url";
import shareStartUrl from "../../../design/sounds/ui-share-start.opus?url";
import shareStopUrl from "../../../design/sounds/ui-share-stop.opus?url";
import switchOffUrl from "../../../design/sounds/ui-switch-off.opus?url";
import switchOnUrl from "../../../design/sounds/ui-switch-on.opus?url";

export type InterfaceSound =
  | "press"
  | "switchOn"
  | "switchOff"
  | "open"
  | "close"
  | "send"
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
  react: [reactUrl],
  navigate: [navigateUrl],
  error: [errorUrl],
  shareStart: [shareStartUrl],
  shareStop: [shareStopUrl],
};

/** The shortest time between two plays of a sound: a burst of presses stays one sound, not a buzz. */
export function shortestRepeatMilliseconds(sound: InterfaceSound): number {
  switch (sound) {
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
