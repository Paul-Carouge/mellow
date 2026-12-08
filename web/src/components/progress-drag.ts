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

/** The value after a key on the knob, or `null` for a key that does not move it. */
export function valueAfterKey(key: string, value: number, maximum: number, isRightToLeft: boolean): number | null {
  const forward = isRightToLeft ? "ArrowLeft" : "ArrowRight";
  const backward = isRightToLeft ? "ArrowRight" : "ArrowLeft";
  switch (key) {
    case forward:
    case "ArrowUp":
      return Math.min(value + 1, maximum);
    case backward:
    case "ArrowDown":
      return Math.max(value - 1, 0);
    case "Home":
      return 0;
    case "End":
      return maximum;
    default:
      return null;
  }
}
