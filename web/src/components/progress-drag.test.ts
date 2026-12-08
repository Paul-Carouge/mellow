import { describe, expect, it } from "vitest";

import { valueAfterKey, valueAtTrackPoint } from "./progress-drag";

describe("a dragged progress bar", () => {
  it("lands on whole steps, held between 0 and the maximum", () => {
    expect(valueAtTrackPoint(150, 100, 200, 10, false)).toBe(3);
    expect(valueAtTrackPoint(50, 100, 200, 10, false)).toBe(0);
    expect(valueAtTrackPoint(400, 100, 200, 10, false)).toBe(10);
    expect(valueAtTrackPoint(150, 100, 200, 10, true)).toBe(8);
    expect(valueAtTrackPoint(150, 100, 0, 10, false)).toBe(0);
  });

  it("moves one step per arrow, to the ends with Home and End", () => {
    expect(valueAfterKey("ArrowRight", 4, 10, false)).toBe(5);
    expect(valueAfterKey("ArrowLeft", 4, 10, false)).toBe(3);
    expect(valueAfterKey("ArrowLeft", 4, 10, true)).toBe(5);
    expect(valueAfterKey("ArrowRight", 10, 10, false)).toBe(10);
    expect(valueAfterKey("ArrowDown", 0, 10, false)).toBe(0);
    expect(valueAfterKey("Home", 4, 10, false)).toBe(0);
    expect(valueAfterKey("End", 4, 10, false)).toBe(10);
    expect(valueAfterKey("a", 4, 10, false)).toBeNull();
  });
});
