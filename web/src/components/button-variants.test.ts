import { describe, expect, it } from "vitest";

import { type ButtonVariant, buttonVariantClasses, hasButtonLip, iconButtonCallerClasses } from "./button-variants";

const DISABLED_WASH = "bg-(--mw-component-button-disabled-background)";

describe("buttonVariantClasses", () => {
  it.each<ButtonVariant>(["primary", "secondary", "danger"])("gives a disabled %s button the disabled wash, never a dimmed fill", (variant) => {
    const classes = buttonVariantClasses(variant, true);
    expect(classes).toContain(DISABLED_WASH);
    expect(classes).toContain("text-(--mw-component-button-disabled-text)");
    expect(classes).not.toContain("opacity-");
    expect(classes).not.toContain(`button-${variant}-background`);
  });

  it("dims a disabled ghost button, which has no fill to swap", () => {
    const classes = buttonVariantClasses("ghost", true);
    expect(classes).toContain("opacity-(--mw-component-button-disabled-opacity)");
    expect(classes).not.toContain(DISABLED_WASH);
  });

  it.each<ButtonVariant>(["primary", "secondary", "danger", "ghost", "on-accent"])("keeps an enabled %s button undimmed", (variant) => {
    const classes = buttonVariantClasses(variant, false);
    expect(classes).not.toContain("opacity-");
    expect(classes).not.toContain(DISABLED_WASH);
  });

  it("fills an enabled primary button with its own background", () => {
    expect(buttonVariantClasses("primary", false)).toContain("bg-(--mw-component-button-primary-background)");
  });
});

describe("hasButtonLip", () => {
  it.each<ButtonVariant>(["primary", "secondary", "danger", "on-accent"])("stands an enabled %s button on its lip", (variant) => {
    expect(hasButtonLip(variant, false)).toBe(true);
    expect(buttonVariantClasses(variant, false)).toContain("[--mw-button-lip:");
  });

  it("leaves a ghost or disabled button flat", () => {
    expect(hasButtonLip("ghost", false)).toBe(false);
    expect(hasButtonLip("primary", true)).toBe(false);
  });
});

describe("iconButtonCallerClasses", () => {
  it("drops the caller's corners, so every icon button is a pebble", () => {
    expect(iconButtonCallerClasses("size-8 rounded-full! rounded-(--mw-x) sm:rounded-sm text-red")).toBe("size-8 text-red");
  });

  it("drops the neutral hover the accent replaces and keeps hovers that say something", () => {
    expect(
      iconButtonCallerClasses(
        "hover:bg-state-hover hover:text-text-normal hover:text-(--mw-component-call-view-hang-up-text-hover) hover:bg-(--mw-y)",
      ),
    ).toBe("hover:text-(--mw-component-call-view-hang-up-text-hover) hover:bg-(--mw-y)");
  });

  it("leaves a close cross only its size and place: the pebble on its lip gives the rest", () => {
    expect(
      iconButtonCallerClasses(
        "absolute top-(--mw-a) size-(--mw-b) border-(length:--mw-c) border-(--mw-d) text-(--mw-e) hover:bg-(--mw-f) hover:text-(--mw-g) focus-visible:focus-ring",
        true,
      ),
    ).toBe("absolute top-(--mw-a) size-(--mw-b) focus-visible:focus-ring");
  });
});
