import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { INTERFACE_SOUND_URLS } from "../lib/interface-sounds";
import { setInterfaceSoundsOff, warmInterfaceSoundsOnFirstInteraction } from "./interface-sounds.svelte";

const EVERY_SOUND_URL = new Set(Object.values(INTERFACE_SOUND_URLS).flat());

describe("warmInterfaceSoundsOnFirstInteraction", () => {
  let fetchSpy: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    vi.useFakeTimers();
    fetchSpy = vi.fn(() => Promise.resolve(new Response()));
    vi.stubGlobal("fetch", fetchSpy);
    vi.stubGlobal("window", new EventTarget());
  });

  afterEach(() => {
    setInterfaceSoundsOff(false);
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it("fetches nothing during startup, then every sound once on the first press", () => {
    warmInterfaceSoundsOnFirstInteraction();
    vi.runAllTimers();
    expect(fetchSpy).not.toHaveBeenCalled();

    window.dispatchEvent(new Event("pointerdown"));
    vi.runAllTimers();
    window.dispatchEvent(new Event("keydown"));
    vi.runAllTimers();

    expect(fetchSpy.mock.calls.map(([url]) => url)).toEqual([...EVERY_SOUND_URL]);
  });

  it("starts on a first key too", () => {
    warmInterfaceSoundsOnFirstInteraction();
    window.dispatchEvent(new Event("keydown"));
    vi.runAllTimers();
    expect(fetchSpy).toHaveBeenCalledTimes(EVERY_SOUND_URL.size);
  });

  it("fetches nothing when the sounds are off or the page stopped waiting", () => {
    setInterfaceSoundsOff(true);
    warmInterfaceSoundsOnFirstInteraction();
    window.dispatchEvent(new Event("pointerdown"));
    vi.runAllTimers();

    setInterfaceSoundsOff(false);
    const stopWaiting = warmInterfaceSoundsOnFirstInteraction();
    stopWaiting();
    window.dispatchEvent(new Event("pointerdown"));
    vi.runAllTimers();

    expect(fetchSpy).not.toHaveBeenCalled();
  });
});
