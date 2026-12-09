import { beforeEach, describe, expect, it, vi } from "vitest";

import GUARD_SOURCE from "../startup-guard.js?raw";
import { SESSION_TRANSPORT_HEADER } from "./lib/api";

/** Just enough of a page for the guard: its window events, storage, reload and `#app`. */
function pageWithGuard(
  storage: Map<string, string> | null = new Map(),
  options: { languages?: string[]; catalogues?: Record<string, string[]> } = {},
) {
  const window = new EventTarget();
  const reload = vi.fn();
  const app = { replaceChildren: vi.fn() };
  const element = () => ({ style: { cssText: "" }, setAttribute: vi.fn(), append: vi.fn(), addEventListener: vi.fn(), focus: vi.fn(), remove: vi.fn() });
  const head = { append: vi.fn() };
  const document = { readyState: "complete", getElementById: () => app, createElement: element, body: { append: vi.fn() }, head };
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
  const languages = options.languages ?? ["fr-FR"];
  // As the network does: a body not read yet fails once the request's signal aborts.
  const fetch = vi.fn((_url: string, init: RequestInit) => {
    const real = new Response('{"id":"1"}', { status: 200 });
    const unlessAborted = <T>(read: () => Promise<T>) =>
      init.signal?.aborted ? Promise.reject(new DOMException("timed out", "TimeoutError")) : read();
    return Promise.resolve({
      status: real.status,
      statusText: real.statusText,
      headers: real.headers,
      text: () => unlessAborted(() => real.text()),
      json: () => unlessAborted(() => real.json()),
    });
  });
  Object.assign(window, { fetch, sessionStorage, location: { reload }, navigator: { language: languages[0], languages } });
  // The guard is a classic script reading globals: these parameters stand in for them. This page
  // started now.
  new Function("window", "document", "performance", "MELLOW_CATALOGUES", GUARD_SOURCE)(
    window,
    document,
    { timeOrigin: Date.now() },
    options.catalogues,
  );
  const preloaded = () => head.append.mock.calls.map(([link]) => link as { rel: string; href: string });
  /** A `<script>` or `<link>` that did not arrive, as the browser reports it. */
  const failToLoad = (tagName: string, rel = "") => {
    const event = new Event("error");
    Object.defineProperty(event, "target", { value: { tagName, rel } });
    window.dispatchEvent(event);
  };
  return { window, reload, app, storage, failToLoad, preloaded, fetch };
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
    const first = pageWithGuard();
    first.failToLoad("LINK", "stylesheet");
    const second = pageWithGuard();
    second.failToLoad("LINK", "modulepreload");

    expect(first.reload).toHaveBeenCalledOnce();
    expect(second.reload).toHaveBeenCalledOnce();
  });

  it("ignores other files that fail, such as an icon", () => {
    const page = pageWithGuard();

    page.failToLoad("LINK", "icon");
    page.failToLoad("IMG");

    expect(page.reload).not.toHaveBeenCalled();
  });

  it("shows a try-again card instead of reloading again when its own reload fails, however late", () => {
    const storage = new Map<string, string>();
    pageWithGuard(storage).failToLoad("SCRIPT");
    vi.advanceTimersByTime(500);

    const reloaded = pageWithGuard(storage);
    // A request that hangs, then times out long after the reload started.
    vi.advanceTimersByTime(90_000);
    reloaded.failToLoad("SCRIPT");

    expect(reloaded.reload).not.toHaveBeenCalled();
    expect(reloaded.app.replaceChildren).toHaveBeenCalledOnce();
  });

  it("reloads again on a page the reader opened long after its last reload", () => {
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

  it("takes its card away when the client starts anyway", () => {
    const storage = new Map<string, string>();
    pageWithGuard(storage).failToLoad("LINK", "stylesheet");
    const reloaded = pageWithGuard(storage);
    reloaded.failToLoad("LINK", "stylesheet");
    const card = reloaded.app.replaceChildren.mock.calls[0]?.[0] as { remove: () => void };

    reloaded.window.dispatchEvent(new Event("mellow:started"));

    expect(card.remove).toHaveBeenCalledOnce();
  });

  it("never reloads by itself when storage is refused, so it cannot loop", () => {
    const page = pageWithGuard(null);

    page.failToLoad("SCRIPT");

    expect(page.reload).not.toHaveBeenCalled();
    expect(page.app.replaceChildren).toHaveBeenCalledOnce();
  });

  it("preloads the reader's catalogue with the entry, instead of after it ran", () => {
    const catalogues = { en: ["/assets/en-A.js", "/assets/plural-B.js"], fr: ["/assets/fr-C.js", "/assets/plural-B.js"] };

    const french = pageWithGuard(new Map(), { languages: ["de-DE", "fr-CA", "en-GB"], catalogues });
    const other = pageWithGuard(new Map(), { languages: ["de-DE"], catalogues });

    expect(french.preloaded().map((link) => [link.rel, link.href])).toEqual([
      ["modulepreload", "/assets/fr-C.js"],
      ["modulepreload", "/assets/plural-B.js"],
    ]);
    expect(other.preloaded().map((link) => link.href)).toEqual(["/assets/en-A.js", "/assets/plural-B.js"]);
  });

  it("preloads nothing where no catalogue list was built in (development)", () => {
    expect(pageWithGuard().preloaded()).toEqual([]);
  });

  it("asks for the session while the client downloads, as the client itself would", () => {
    const page = pageWithGuard();

    expect(page.fetch).toHaveBeenCalledWith("/api/v1/users/@me", {
      credentials: "same-origin",
      headers: { [SESSION_TRANSPORT_HEADER]: "cookie" },
      signal: expect.any(AbortSignal),
    });
    expect((page.window as unknown as { mellowSessionCheck: unknown }).mellowSessionCheck).toBeInstanceOf(Promise);
  });

  it("reads the session answer at once, so its timeout can never cut a body the client reads later", async () => {
    const timeout = new AbortController();
    vi.spyOn(AbortSignal, "timeout").mockReturnValue(timeout.signal);
    const page = pageWithGuard();
    const check = (page.window as unknown as { mellowSessionCheck: Promise<Response> }).mellowSessionCheck;

    const answer = await check;
    // The client's modules took longer than the timeout to arrive.
    timeout.abort();

    // An answer held in memory: reading it later needs neither the network nor the signal.
    expect(answer.status).toBe(200);
    expect(await answer.json()).toEqual({ id: "1" });
  });
});

