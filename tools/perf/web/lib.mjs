// Shared helpers for the web client's performance scripts: a raw CDP driver over Playwright's
// chrome-headless-shell (no npm dependency), device profiles, sign-in by cookie, statistics.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

export const HERE = dirname(fileURLToPath(import.meta.url));
export const ORIGIN = process.env.ORIGIN ?? "http://127.0.0.1:18082";
export const OUT = join(HERE, "out");
export const SEED_FILE = join(HERE, ".seed.json");
export const SESSION_COOKIE_NAME = "__Host-mellow_session";
export const sleep = (milliseconds) => new Promise((resolve) => setTimeout(resolve, milliseconds));

/** Never measure anything but a local instance. */
if (!/^http:\/\/(127\.0\.0\.1|localhost)(:\d+)?$/.test(ORIGIN)) {
  throw new Error(`ORIGIN must be a local instance, got ${ORIGIN}`);
}

mkdirSync(OUT, { recursive: true });

/** Playwright's headless shell (see docs/development-notes.md, "Developing on Windows"). */
export function headlessShellPath() {
  if (process.env.CHROME_PATH) return process.env.CHROME_PATH;
  const root = join(process.env.LOCALAPPDATA ?? "", "ms-playwright");
  const folder = readdirSync(root).filter((name) => name.startsWith("chromium_headless_shell-")).sort().at(-1);
  if (!folder) throw new Error(`no chromium_headless_shell-* under ${root}; set CHROME_PATH`);
  const path = join(root, folder, "chrome-headless-shell-win64", "chrome-headless-shell.exe");
  if (!existsSync(path)) throw new Error(`missing ${path}; set CHROME_PATH`);
  return path;
}

export function readSeed() {
  if (!existsSync(SEED_FILE)) throw new Error(`run seed.mjs first (${SEED_FILE} missing)`);
  return JSON.parse(readFileSync(SEED_FILE, "utf8"));
}

/** Starts a fresh browser profile and returns the page session plus the browser's debugging port. */
export async function launch({ extraArguments = [] } = {}) {
  const profile = mkdtempSync(join(tmpdir(), "mellow-perf-"));
  const child = spawn(
    headlessShellPath(),
    [
      // Port 0: the browser picks a free port and writes it to DevToolsActivePort. A fixed or
      // random port can land on another script's browser, which then gets measured instead.
      "--remote-debugging-port=0",
      `--user-data-dir=${profile}`,
      "--no-first-run",
      "--hide-scrollbars",
      "--force-color-profile=srgb",
      "--enable-precise-memory-info",
      "--autoplay-policy=no-user-gesture-required",
      ...extraArguments,
      "about:blank",
    ],
    { stdio: "ignore" },
  );
  let version;
  let port;
  for (let attempt = 0; attempt < 100 && !version; attempt++) {
    try {
      port ??= Number(readFileSync(join(profile, "DevToolsActivePort"), "utf8").split("\n")[0]) || undefined;
      if (!port) throw new Error("port not written yet");
      version = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
    } catch {
      await sleep(100);
    }
  }
  if (!version) throw new Error("the headless shell did not open its debugging port");
  const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  const session = await connect(targets.find((target) => target.type === "page").webSocketDebuggerUrl);
  session.port = port;
  session.close = async () => {
    try {
      const browser = await connect(version.webSocketDebuggerUrl);
      await Promise.race([browser.send("Browser.close"), sleep(2000)]);
    } catch {
      // The browser may already be gone; the kill below still runs.
    }
    child.kill();
    await sleep(500);
    try {
      rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
    } catch (error) {
      // Windows may still hold a file of the exiting browser: a leftover temp folder is harmless.
      console.warn(`left ${profile}: ${error.code}`);
    }
  };
  return session;
}

export async function connect(url) {
  const socket = new WebSocket(url);
  socket.binaryType = "arraybuffer";
  await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = reject;
  });
  let nextId = 1;
  const pending = new Map();
  const listeners = new Set();
  // A browser that went away must fail the pending calls, not leave the script waiting forever.
  socket.onclose = () => {
    for (const { reject, method } of pending.values()) reject(new Error(`${method}: the browser closed the connection`));
    pending.clear();
  };
  socket.onmessage = (message) => {
    const frame = JSON.parse(message.data);
    if (frame.id && pending.has(frame.id)) {
      const { resolve, reject, method } = pending.get(frame.id);
      pending.delete(frame.id);
      if (frame.error) reject(new Error(`${method}: ${JSON.stringify(frame.error)}`));
      else resolve(frame.result);
    } else if (frame.method) {
      for (const listener of listeners) listener(frame);
    }
  };
  return {
    send(method, params = {}) {
      const id = nextId++;
      socket.send(JSON.stringify({ id, method, params }));
      return new Promise((resolve, reject) => pending.set(id, { resolve, reject, method }));
    },
    on(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    /** Resolves with the next event of that name (optionally matching a predicate). */
    once(method, predicate = () => true, timeoutMilliseconds = 30000) {
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          listeners.delete(listener);
          reject(new Error(`timed out waiting for ${method}`));
        }, timeoutMilliseconds);
        const listener = (frame) => {
          if (frame.method === method && predicate(frame.params)) {
            clearTimeout(timer);
            listeners.delete(listener);
            resolve(frame.params);
          }
        };
        listeners.add(listener);
      });
    },
  };
}

/** Phone: a 390×844 Android at DPR 3; desktop: 1440×900 at DPR 1. `cpu` is the slowdown factor. */
export const DEVICES = {
  mobile: { width: 390, height: 844, deviceScaleFactor: 3, mobile: true, cpu: 4 },
  desktop: { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false, cpu: 1 },
};

export async function emulate(session, deviceName, { cpu } = {}) {
  const device = DEVICES[deviceName];
  if (!device) throw new Error(`unknown device ${deviceName}`);
  await session.send("Emulation.setDeviceMetricsOverride", {
    width: device.width,
    height: device.height,
    deviceScaleFactor: device.deviceScaleFactor,
    mobile: device.mobile,
  });
  if (device.mobile) {
    await session.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
    await session.send("Emulation.setUserAgentOverride", {
      userAgent:
        "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36",
    });
  }
  await session.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }] });
  await session.send("Emulation.setCPUThrottlingRate", { rate: cpu ?? device.cpu });
}

export async function evaluate(session, expression) {
  const result = await session.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (result.exceptionDetails) {
    throw new Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
  }
  return result.result.value;
}

/** Puts the seeded session cookie in the browser, so the page opens signed in. */
export async function setSessionCookie(session, token) {
  await session.send("Network.enable");
  await session.send("Network.setCookie", {
    name: SESSION_COOKIE_NAME,
    value: token,
    url: `${ORIGIN}/`,
    path: "/",
    secure: true,
    httpOnly: true,
    sameSite: "Strict",
  });
}

export async function waitFor(session, expression, { timeoutMilliseconds = 30000, intervalMilliseconds = 50 } = {}) {
  const deadline = Date.now() + timeoutMilliseconds;
  for (;;) {
    const value = await evaluate(session, expression);
    if (value) return value;
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${expression}`);
    await sleep(intervalMilliseconds);
  }
}

/** The signed-in shell is ready once the message list shows its newest message. */
export const SHELL_READY = `!!document.querySelector('[data-row-key]')`;

export async function openSignedIn(session, token, path = "/") {
  await setSessionCookie(session, token);
  await session.send("Page.enable");
  await session.send("Page.navigate", { url: ORIGIN + path });
  await waitFor(session, SHELL_READY, { timeoutMilliseconds: 60000 });
}

/** The ten seeded channels (with messages) a visit goes through, in sidebar order. */
export const VISITED_CHANNELS = ["annonces", "regles", "presentations", "bavardage", "jeux-video", "musique", "cinema", "lecture", "rust", "svelte"];

/** A button by its accessible name, ignoring the unread suffix ("bavardage, unread"). */
export const buttonNamed = (name) =>
  `[...document.querySelectorAll('button')].find((button) => (button.getAttribute('aria-label') ?? '').split(',')[0] === ${JSON.stringify(name)} && button.getBoundingClientRect().width > 0)`;

const OPEN_NAVIGATOR = "Open servers and channels";
const isNavigatorClosed = `(() => { const toggle = document.querySelector('button[aria-label="${OPEN_NAVIGATOR}"]'); if (!toggle) return false; const box = toggle.getBoundingClientRect(); return box.width > 0 && document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2)?.closest('button') === toggle; })()`;

/** Taps (phone) or clicks (desktop) the named button; on a phone opens the navigator first when needed. */
export async function activateNamed(session, name, device, beforePress = async () => {}) {
  if (device === "mobile" && (await evaluate(session, isNavigatorClosed)) && !(await isVisible(session, buttonNamed(name)))) {
    await tap(session, await centerOf(session, `document.querySelector('button[aria-label="${OPEN_NAVIGATOR}"]')`));
    await waitFor(session, `(${buttonNamed(name)})?.getBoundingClientRect().left >= 0`);
    await sleep(400);
  }
  const point = await centerOf(session, buttonNamed(name));
  if (!point) throw new Error(`no button named ${name}`);
  await beforePress();
  if (device === "mobile") await tap(session, point);
  else await click(session, point);
}

async function isVisible(session, elementExpression) {
  return evaluate(session, `(() => { const element = ${elementExpression}; if (!element) return false; const box = element.getBoundingClientRect(); const hit = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2); return !!hit && (hit === element || element.contains(hit)); })()`);
}

const NAVIGATOR_OPEN = `!!document.querySelector('dialog[open][aria-label="Servers and channels"]')`;
/** On a phone, the navigator stays open under User settings: Esc closes it too. */
export async function closeNavigator(session) {
  if (await evaluate(session, NAVIGATOR_OPEN)) {
    await pressKey(session, "Escape");
    await waitFor(session, `!${NAVIGATOR_OPEN}`);
    await sleep(300);
  }
}

/** Opens a channel and waits until its list shows messages. */
export async function openChannel(session, name, device) {
  await activateNamed(session, name, device);
  await waitFor(session, `[...document.querySelectorAll('ol[aria-label]')].some((list) => list.getAttribute('aria-label').endsWith('#${name}') && list.querySelector('[data-row-key]'))`);
}

// Dialogs are modal <dialog>s; menus, pickers and the phone's navigator are popovers. An action
// opens a surface when one appears that was not open before it (the navigator may stay open).
const OPEN_SURFACES = "dialog[open], :popover-open";
export async function noteOpenSurfaces(session) {
  await evaluate(session, `(() => { document.querySelectorAll('[data-perf-surface]').forEach((element) => element.removeAttribute('data-perf-surface'));
    document.querySelectorAll('${OPEN_SURFACES}').forEach((element) => element.setAttribute('data-perf-surface', 'before')); return true; })()`);
}
export async function waitForNewSurface(session) {
  await waitFor(session, `(() => { const surface = [...document.querySelectorAll('${OPEN_SURFACES}')].find((element) => !element.hasAttribute('data-perf-surface'));
    if (surface) surface.setAttribute('data-perf-surface', 'opened'); return !!surface; })()`);
}
export async function waitForSurfaceClosed(session) {
  await waitFor(session, `![...document.querySelectorAll('[data-perf-surface=opened]')].some((element) => element.matches('${OPEN_SURFACES}'))`);
}

/** Centre of the first element the expression returns, scrolled into view; null when absent. */
export async function centerOf(session, elementExpression) {
  return evaluate(
    session,
    `(() => { const element = ${elementExpression}; if (!element) return null; element.scrollIntoView({ block: "nearest" });
      const box = element.getBoundingClientRect(); return { x: box.x + box.width / 2, y: box.y + box.height / 2 }; })()`,
  );
}

/** A trusted mouse click (left, or right for a context menu) at a point. */
export async function click(session, { x, y }, button = "left") {
  await session.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
  await session.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button, buttons: button === "left" ? 1 : 2, clickCount: 1 });
  await session.send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button, buttons: 0, clickCount: 1 });
}

/** A trusted touch tap, or a long press when `holdMilliseconds` is set. */
export async function tap(session, { x, y }, holdMilliseconds = 0) {
  await session.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
  if (holdMilliseconds) await sleep(holdMilliseconds);
  await session.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
}

const KEY_CODES = { Escape: 27, Enter: 13, Backspace: 8 };
export async function pressKey(session, key, modifiers = 0) {
  const code = KEY_CODES[key];
  await session.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key, code: key, windowsVirtualKeyCode: code, modifiers });
  await session.send("Input.dispatchKeyEvent", { type: "keyUp", key, code: key, windowsVirtualKeyCode: code, modifiers });
}

/** Types like a person: keyDown with text, keyUp, for each character. */
export async function typeText(session, text, delayMilliseconds = 40) {
  for (const character of text) {
    await session.send("Input.dispatchKeyEvent", { type: "keyDown", key: character, text: character, unmodifiedText: character });
    await session.send("Input.dispatchKeyEvent", { type: "keyUp", key: character });
    await sleep(delayMilliseconds);
  }
}

export async function collectGarbage(session) {
  await session.send("HeapProfiler.enable");
  for (let pass = 0; pass < 3; pass++) await session.send("HeapProfiler.collectGarbage");
}

export async function heapAndNodes(session) {
  await session.send("Performance.enable");
  const { metrics } = await session.send("Performance.getMetrics");
  const metric = (name) => metrics.find((entry) => entry.name === name)?.value;
  return {
    heapUsedMiB: +(metric("JSHeapUsedSize") / 1048576).toFixed(2),
    heapTotalMiB: +(metric("JSHeapTotalSize") / 1048576).toFixed(2),
    domNodes: await evaluate(session, "document.getElementsByTagName('*').length"),
    listeners: metric("JSEventListeners"),
    documents: metric("Documents"),
  };
}

export function median(values) {
  const sorted = values.filter((value) => Number.isFinite(value)).sort((a, b) => a - b);
  if (sorted.length === 0) return NaN;
  const middle = sorted.length >> 1;
  return sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
}

export function percentile(values, fraction) {
  const sorted = values.filter((value) => Number.isFinite(value)).sort((a, b) => a - b);
  if (sorted.length === 0) return NaN;
  return sorted[Math.min(sorted.length - 1, Math.floor(fraction * sorted.length))];
}

/** "median (min–max)" for a list of runs. */
export function summary(values, digits = 0) {
  const finite = values.filter((value) => Number.isFinite(value));
  if (finite.length === 0) return "n/a";
  const format = (value) => value.toFixed(digits);
  return `${format(median(finite))} (${format(Math.min(...finite))}–${format(Math.max(...finite))})`;
}

/** Runs `measure` `runs` times, each in a fresh browser, and returns the list of results. */
export async function repeat(runs, measure) {
  const results = [];
  for (let run = 1; run <= runs; run++) {
    results.push(await measure(run));
  }
  return results;
}

export function argument(name, fallback) {
  const prefix = `--${name}=`;
  const found = process.argv.find((value) => value.startsWith(prefix));
  return found ? found.slice(prefix.length) : fallback;
}
