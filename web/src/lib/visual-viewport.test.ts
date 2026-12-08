import { describe, expect, it, vi } from "vitest";

import { VISUAL_VIEWPORT_HEIGHT_PROPERTY, followVisualViewport } from "./visual-viewport";

function fakeViewport(height: number) {
  return Object.assign(new EventTarget(), { height, scale: 1 });
}

function fakeRoot() {
  const properties = new Map<string, string>();
  return {
    properties,
    style: {
      setProperty: (name: string, value: string) => void properties.set(name, value),
      removeProperty: (name: string) => {
        properties.delete(name);
        return "";
      },
    },
  };
}

describe("followVisualViewport", () => {
  it("gives the page the height left above the soft keyboard", () => {
    const viewport = fakeViewport(844);
    const root = fakeRoot();
    const scrollToTop = vi.fn();
    followVisualViewport(viewport, root, scrollToTop);
    expect(root.properties.get(VISUAL_VIEWPORT_HEIGHT_PROPERTY)).toBe("844px");

    // iOS opens its keyboard over the page and scrolls the page up to show the field.
    viewport.height = 508;
    viewport.dispatchEvent(new Event("resize"));

    expect(root.properties.get(VISUAL_VIEWPORT_HEIGHT_PROPERTY)).toBe("508px");
    expect(scrollToTop).toHaveBeenCalled();
  });

  it("leaves the shell alone while the reader zooms in with two fingers", () => {
    const viewport = fakeViewport(844);
    const root = fakeRoot();
    const scrollToTop = vi.fn();
    followVisualViewport(viewport, root, scrollToTop);
    scrollToTop.mockClear();

    viewport.scale = 2;
    viewport.height = 422;
    viewport.dispatchEvent(new Event("resize"));

    expect(root.properties.get(VISUAL_VIEWPORT_HEIGHT_PROPERTY)).toBe("844px");
    expect(scrollToTop).not.toHaveBeenCalled();
  });

  it("stops following and lets the page take the whole window again once released", () => {
    const viewport = fakeViewport(844);
    const root = fakeRoot();
    const release = followVisualViewport(viewport, root, () => {});

    release();
    viewport.height = 508;
    viewport.dispatchEvent(new Event("resize"));

    expect(root.properties.has(VISUAL_VIEWPORT_HEIGHT_PROPERTY)).toBe(false);
  });
});
