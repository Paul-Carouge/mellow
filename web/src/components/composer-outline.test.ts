import { describe, expect, it } from "vitest";

import { barRadiusAtProgress, bubbleAtProgress, composerOutlinePath, fitsOnOneLine, springStep } from "./composer-outline";

const SIZE = { end: 364, width: 180, rise: 44, fillet: 14, topRadius: 28, startShare: 0.55 };

describe("composer outline", () => {
  it("is the plain pill without a bubble", () => {
    expect(composerOutlinePath(400, 56, 28, null)).toBe(
      "M28 0 L372 0 A28 28 0 0 1 400 28 L400 28 A28 28 0 0 1 372 56 L28 56 A28 28 0 0 1 0 28 L0 28 A28 28 0 0 1 28 0 Z",
    );
  });

  it("rises the bubble on the top edge with hollow shoulders, ending where it was asked", () => {
    const bubble = bubbleAtProgress(SIZE, 1);
    expect(bubble).toEqual({ start: 184, end: 364, rise: 44, fillet: 14, topRadius: 28 });
    const path = composerOutlinePath(400, 120, 22, bubble);
    expect(path).toContain("L170 0 A14 14 0 0 0 184 -14");
    expect(path).toContain("L336 -44 A28 28 0 0 1 364 -16 L364 -14 A14 14 0 0 0 378 0 L378 0");
  });

  it("keeps the right shoulder clear of the bar's corner", () => {
    const bubble = bubbleAtProgress(SIZE, 1);
    // The shoulder ends where the multiline corner starts.
    expect((bubble?.end ?? 0) + (bubble?.fillet ?? 0)).toBeLessThanOrEqual(400 - 22);
  });

  it("grows from its end and from nothing", () => {
    expect(bubbleAtProgress(SIZE, 0)).toBeNull();
    const early = bubbleAtProgress(SIZE, 0.2);
    expect(early?.end).toBe(364);
    expect(early?.start).toBeGreaterThan(184);
    // The shoulders and the top's corners never ask for more than the rise.
    expect((early?.fillet ?? 0) + (early?.topRadius ?? 0)).toBeLessThanOrEqual(early?.rise ?? 0);
  });

  it("bounces above its rise without widening past its size", () => {
    const bounce = bubbleAtProgress(SIZE, 1.1);
    expect(bounce?.rise).toBeCloseTo(48.4);
    expect(bounce?.start).toBe(184);
  });

  it("calms the bar's corners as the bubble grows", () => {
    expect(barRadiusAtProgress(28, 22, 0)).toBe(28);
    expect(barRadiusAtProgress(28, 22, 1)).toBe(22);
    expect(barRadiusAtProgress(28, 22, 1.2)).toBe(22);
  });
});

describe("bubble spring", () => {
  it("passes its target once, then settles on it", () => {
    let state = { position: 0, velocity: 0 };
    let peak = 0;
    for (let frame = 0; frame < 120; frame += 1) {
      state = springStep(state.position, state.velocity, 1, 0.48, 0.5, 1 / 60);
      peak = Math.max(peak, state.position);
    }
    expect(peak).toBeGreaterThan(1.05);
    expect(peak).toBeLessThan(1.3);
    expect(state.position).toBeCloseTo(1, 2);
  });
});

describe("one line or several", () => {
  it("decides from the single-line width, whatever the layout shows now", () => {
    expect(fitsOnOneLine("Bonjour", 60, 300)).toBe(true);
    expect(fitsOnOneLine("long", 301, 300)).toBe(false);
    expect(fitsOnOneLine("a\nb", 10, 300)).toBe(false);
  });
});
