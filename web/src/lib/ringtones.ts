// The call sounds (ADR-0062): the ringtone of an incoming call and the caller's waiting tone, the
// owner's "Mellow" pair, with their Christmas versions from 1 to 31 December, by the device's
// local date, without a setting. The files live in design/sounds/ (Ogg Opus, looped while the call
// rings); Vite hashes and caches them for good. Mirrors `mellow_client_core::ringtones`.
import standardRingtoneUrl from "../../../design/sounds/ringtone.opus?url";
import christmasRingtoneUrl from "../../../design/sounds/ringtone-christmas.opus?url";
import standardRingbackUrl from "../../../design/sounds/ringback.opus?url";
import christmasRingbackUrl from "../../../design/sounds/ringback-christmas.opus?url";

export type Ringtone = "standard" | "christmas";

/** December, as `Date.getMonth()` counts (0-based). */
const CHRISTMAS_RINGTONE_MONTH_INDEX = 11;

/** The ringtone for this local date: the Christmas one all December. */
export function ringtoneFor(localDate: Date): Ringtone {
  return localDate.getMonth() === CHRISTMAS_RINGTONE_MONTH_INDEX ? "christmas" : "standard";
}

/** Where the ringtone's file is served from. */
export function ringtoneUrl(ringtone: Ringtone): string {
  return ringtone === "christmas" ? christmasRingtoneUrl : standardRingtoneUrl;
}

/** Where the caller's waiting tone of the same season is served from. */
export function ringbackUrl(ringtone: Ringtone): string {
  return ringtone === "christmas" ? christmasRingbackUrl : standardRingbackUrl;
}
