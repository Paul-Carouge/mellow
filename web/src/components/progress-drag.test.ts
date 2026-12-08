import { describe, expect, it } from "vitest";

import { createValueSender, knobPressPoint, movedKnobPress, trackPointOfValue, valueAfterKey, valueAtTrackPoint } from "./progress-drag";

describe("a dragged progress bar", () => {
  it("lands on whole steps, held between 0 and the maximum", () => {
    expect(valueAtTrackPoint(150, 100, 200, 10, false)).toBe(3);
    expect(valueAtTrackPoint(50, 100, 200, 10, false)).toBe(0);
    expect(valueAtTrackPoint(400, 100, 200, 10, false)).toBe(10);
    expect(valueAtTrackPoint(150, 100, 200, 10, true)).toBe(8);
    expect(valueAtTrackPoint(150, 100, 0, 10, false)).toBe(0);
  });

  it("finds a value's point back where it stands", () => {
    for (const isRightToLeft of [false, true]) {
      for (const value of [0, 3, 10]) {
        expect(valueAtTrackPoint(trackPointOfValue(value, 100, 200, 10, isRightToLeft), 100, 200, 10, isRightToLeft)).toBe(value);
      }
    }
  });

  it("changes nothing on a click, nor before the press moves past the start distance", () => {
    // Grabbed off the knob's centre, on a bar at 0 whose knob sits clear of the track's start.
    const press = { startX: 114, startPoint: trackPointOfValue(0, 100, 200, 10, false), hasMoved: false };
    expect(knobPressPoint(movedKnobPress(press, 114, 4), 114)).toBeNull();
    expect(knobPressPoint(movedKnobPress(press, 117, 4), 117)).toBeNull();
    const moved = movedKnobPress(press, 134, 4);
    expect(valueAtTrackPoint(knobPressPoint(moved, 134)!, 100, 200, 10, false)).toBe(1);
    // Once moved, it follows back to the start too.
    expect(valueAtTrackPoint(knobPressPoint(movedKnobPress(moved, 114, 4), 114)!, 100, 200, 10, false)).toBe(0);
  });

  it("moves one step per arrow, a tenth per page key, to the ends with Home and End", () => {
    expect(valueAfterKey("ArrowRight", 4, 10, false)).toBe(5);
    expect(valueAfterKey("ArrowLeft", 4, 10, false)).toBe(3);
    expect(valueAfterKey("ArrowLeft", 4, 10, true)).toBe(5);
    expect(valueAfterKey("ArrowRight", 10, 10, false)).toBe(10);
    expect(valueAfterKey("ArrowDown", 0, 10, false)).toBe(0);
    expect(valueAfterKey("PageUp", 40, 100, false)).toBe(50);
    expect(valueAfterKey("PageDown", 5, 100, false)).toBe(0);
    expect(valueAfterKey("PageUp", 2, 5, false)).toBe(3);
    expect(valueAfterKey("Home", 4, 10, false)).toBe(0);
    expect(valueAfterKey("End", 4, 10, false)).toBe(10);
    expect(valueAfterKey("a", 4, 10, false)).toBeNull();
  });

  it("keeps showing the latest value sent when an earlier send is answered", async () => {
    const shown: (number | null)[] = [];
    const sendValue = createValueSender((value) => shown.push(value));
    const answers: (() => void)[] = [];
    const send = () => new Promise<void>((resolve) => answers.push(resolve));
    const first = sendValue(40, send);
    const second = sendValue(60, send);
    answers[0]!();
    await first;
    expect(shown).toEqual([40, 60]);
    answers[1]!();
    await second;
    expect(shown).toEqual([40, 60, null]);
  });
});
