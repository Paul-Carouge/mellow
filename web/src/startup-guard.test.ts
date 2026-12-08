import { beforeEach, describe, expect, it, vi } from "vitest";

import GUARD_SOURCE from "../public/startup-guard.js?raw";

/** Just enough of a page for the guard: its window events, storage, reload and `#app`. */
function pageWithGuard(storage: Map<string, string> | null = new Map()) {
  const window = new EventTarget();
  const reload = vi.fn();
  const app = { replaceChildren: vi.fn() };
  const element = () => ({ style: { cssText: "" }, setAttribute: vi.fn(), append: vi.fn(), addEventListener: vi.fn(), focus: vi.fn() });
  const document = { readyState: "complete", getElementById: () => app, createElement: element, body: { append: vi.fn() } };
  const sessionStorage = {
    getItem: (key: string) => {
      if (!storage) throw new Error("storage refused");
      return storage.get(key) ?? null;
    },
    setItem: (key: string, value: string) => {
      if (!storage) throw new Error("storage refused");
      storage.set(key, value);
    },
    removeItem: (key: string) => storage?.delete(key),
  };
  Object.assign(window, { sessionStorage, location: { reload }, navigator: { language: "fr-FR" } });
  // The guard is a classic script reading globals: these parameters stand in for them.
  new Function("window", "document", GUARD_SOURCE)(window, document);
  /** A `<script>` or `<link>` that did not arrive, as the browser reports it. */
  const failToLoad = (tagName: string, rel = "") => {
    const event = new Event("error");
    Object.defineProperty(event, "target", { value: { tagName, rel } });
    window.dispatchEvent(event);
  };
  return { window, reload, app, storage, failToLoad };
}

describe("startup guard", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(1_000_000);
    return () => vi.useRealTimers();
  });

  it("reloads once when a startup script fails to arrive", () => {
    const page = pageWithGuard();

    page.failToLoad("SCRIPT");

    expect(page.reload).toHaveBeenCalledOnce();
    expect(page.app.replaceChildren).not.toHaveBeenCalled();
  });

  it("reloads when the stylesheet or a preloaded module fails to arrive", () => {
    pageWithGuard().failToLoad("LINK", "stylesheet");
    const second = pageWithGuard();
    second.failToLoad("LINK", "modulepreload");

    expect(second.reload).toHaveBeenCalledOnce();
  });

  it("ignores other files that fail, such as an icon", () => {
    const page = pageWithGuard();

    page.failToLoad("LINK", "icon");
    page.failToLoad("IMG");

    expect(page.reload).not.toHaveBeenCalled();
  });

  it("shows a try-again card instead of reloading again right after its own reload", () => {
    const storage = new Map<string, string>();
    pageWithGuard(storage).failToLoad("SCRIPT");
    vi.advanceTimersByTime(5_000);

    const reloaded = pageWithGuard(storage);
    reloaded.failToLoad("SCRIPT");

    expect(reloaded.reload).not.toHaveBeenCalled();
    expect(reloaded.app.replaceChildren).toHaveBeenCalledOnce();
  });

  it("reloads again once its last reload is long past", () => {
    const storage = new Map<string, string>();
    pageWithGuard(storage).failToLoad("SCRIPT");
    vi.advanceTimersByTime(60_000);

    const later = pageWithGuard(storage);
    later.failToLoad("SCRIPT");

    expect(later.reload).toHaveBeenCalledOnce();
  });

  it("recovers when the client says its startup failed after its modules ran", () => {
    const page = pageWithGuard();

    page.window.dispatchEvent(new Event("mellow:startup-failed"));

    expect(page.reload).toHaveBeenCalledOnce();
  });

  it("leaves failures after startup to the client", () => {
    const page = pageWithGuard();
    page.window.dispatchEvent(new Event("mellow:started"));

    page.failToLoad("SCRIPT");

    expect(page.reload).not.toHaveBeenCalled();
    expect(page.app.replaceChildren).not.toHaveBeenCalled();
  });

  it("never reloads by itself when storage is refused, so it cannot loop", () => {
    const page = pageWithGuard(null);

    page.failToLoad("SCRIPT");

    expect(page.reload).not.toHaveBeenCalled();
    expect(page.app.replaceChildren).toHaveBeenCalledOnce();
  });
});
