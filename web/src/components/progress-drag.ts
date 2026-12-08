// Where a dragged progress bar's knob lands (owner, 2026-12-08): whole steps of the bar, 0 to its
// maximum. No DOM here; `ProgressMeter.svelte` measures the track and calls these.

/** The value under a pointer at `clientX` on a track starting at `left`, `width` wide. */
export function valueAtTrackPoint(clientX: number, left: number, width: number, maximum: number, isRightToLeft: boolean): number {
  if (width <= 0 || maximum <= 0) {
    return 0;
  }
  const share = Math.min(Math.max((clientX - left) / width, 0), 1);
  return Math.round((isRightToLeft ? 1 - share : share) * maximum);
}

/** Where `value` stands on a track starting at `left`, `width` wide: `valueAtTrackPoint`'s inverse. */
export function trackPointOfValue(value: number, left: number, width: number, maximum: number, isRightToLeft: boolean): number {
  const share = maximum > 0 ? value / maximum : 0;
  return left + (isRightToLeft ? 1 - share : share) * width;
}

/** A press on the knob: where the pointer went down and where the bar's value stood then. */
export interface KnobPress {
  readonly startX: number;
  readonly startPoint: number;
  /** Past the start distance once: from then on the knob follows every move. */
  readonly hasMoved: boolean;
}

/** The press after the pointer reached `clientX`. */
export function movedKnobPress(press: KnobPress, clientX: number, startDistance: number): KnobPress {
  return press.hasMoved || Math.abs(clientX - press.startX) < startDistance ? press : { ...press, hasMoved: true };
}

/**
 * The track point the value follows with the pointer at `clientX`: it moves as far as the pointer
 * did, wherever on the knob it was grabbed. `null` until the press moved, so a click on the knob
 * changes nothing.
 */
export function knobPressPoint(press: KnobPress, clientX: number): number | null {
  return press.hasMoved ? press.startPoint + clientX - press.startX : null;
}

/** The value after a key on the knob, or `null` for a key that does not move it. */
export function valueAfterKey(key: string, value: number, maximum: number, isRightToLeft: boolean): number | null {
  const forward = isRightToLeft ? "ArrowLeft" : "ArrowRight";
  const backward = isRightToLeft ? "ArrowRight" : "ArrowLeft";
  // A tenth of the bar, at least one step.
  const page = Math.max(1, Math.round(maximum / 10));
  switch (key) {
    case forward:
    case "ArrowUp":
      return Math.min(value + 1, maximum);
    case backward:
    case "ArrowDown":
      return Math.max(value - 1, 0);
    case "PageUp":
      return Math.min(value + page, maximum);
    case "PageDown":
      return Math.max(value - page, 0);
    case "Home":
      return 0;
    case "End":
      return maximum;
    default:
      return null;
  }
}

/**
 * Sends a let-go value through `send` and shows it (`onshown`) until the instance answers; with
 * two sends in flight, only the latest one's answer puts the bar back on its own value.
 */
export function createValueSender(onshown: (value: number | null) => void): (value: number, send: (value: number) => Promise<unknown>) => Promise<void> {
  let latestSend = 0;
  return async (value, send) => {
    const thisSend = ++latestSend;
    onshown(value);
    try {
      await send(value);
    } finally {
      if (thisSend === latestSend) {
        onshown(null);
      }
    }
  };
}
