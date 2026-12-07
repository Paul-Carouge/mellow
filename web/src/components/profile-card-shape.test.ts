import { describe, expect, it } from "vitest";

import { profileBump } from "./profile-card-shape";

describe("profileBump", () => {
  it("joins the disc and the edge with fillets tangent to both", () => {
    const radius = 62;
    const rise = 40;
    const fillet = 14;
    const bump = profileBump(radius, rise, fillet);
    // The fillet's centre is one fillet radius above the edge and touches the disc from outside.
    const filletCentre = { x: 0, y: rise - fillet };
    const discCentre = { x: bump.centreX, y: radius };
    expect(Math.hypot(discCentre.x - filletCentre.x, discCentre.y - filletCentre.y)).toBeCloseTo(radius + fillet, 6);
    expect(bump.width).toBeCloseTo(2 * bump.centreX, 6);
    expect(bump.path.startsWith("M0 42 V40 A14 14 0 0 0")).toBe(true);
    expect(bump.height).toBe(42);
    expect(bump.path).toContain("A62 62 0 0 1");
  });

  it("takes the long way round once the disc rises past its middle", () => {
    expect(profileBump(20, 36, 6).path).toContain("A20 20 0 1 1");
  });

  it("refuses a bump that cannot be drawn", () => {
    expect(() => profileBump(10, 25, 4)).toThrow(RangeError);
    expect(() => profileBump(10, 0, 4)).toThrow(RangeError);
  });
});
