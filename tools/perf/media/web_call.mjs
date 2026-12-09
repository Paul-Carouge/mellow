// A real call between headless Chromium pages on the web client (tools/perf/media/README.md):
// accounts, a server and a voice channel are created on a local test instance through its REST
// API, then N pages sign in through the dev server, join, share a screen, turn a camera on, and
// report the join and first-picture times and WebRTC's getStats. No dependency: Node 22 or later
// (global WebSocket and fetch) and Playwright's chrome-headless-shell.
//
//   node tools/perf/media/web_call.mjs --chrome <chrome-headless-shell.exe> --participants 2 \
//       [--instance http://127.0.0.1:8080] [--web http://127.0.0.1:5173] [--video file.y4m] \
//       [--out <dir>]
//
// Never point it at a production instance: it registers accounts.

import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const argumentsList = process.argv.slice(2);
const option = (name, fallback) => {
  const index = argumentsList.indexOf(name);
  return index >= 0 ? argumentsList[index + 1] : fallback;
};
const CHROME = option("--chrome");
const PARTICIPANTS = Number(option("--participants", "2"));
const INSTANCE = option("--instance", "http://127.0.0.1:8080");
const WEB = option("--web", "http://127.0.0.1:5173");
const VIDEO_FILE = option("--video");
const OUT = option("--out") ?? mkdtempSync(join(tmpdir(), "mellow-web-call-"));
const DEBUGGING_PORT = Number(option("--port", "9341"));
const STEADY_SECONDS = Number(option("--steady", "12"));
const PASSWORD = "perf-media-password-1";
const isLocal = /^http:\/\/(127\.0\.0\.1|localhost)(:\d+)?$/.test(INSTANCE);
if (!CHROME || !isLocal) {
  console.error("usage: --chrome <chrome-headless-shell> (and a local --instance only)");
  process.exit(2);
}
mkdirSync(OUT, { recursive: true });
const sleep = (milliseconds) => new Promise((resolve) => setTimeout(resolve, milliseconds));

// --- Seeding through the REST API -----------------------------------------------------------

async function api(method, path, token, body) {
  const response = await fetch(`${INSTANCE}/api/v1/${path}`, {
    method,
    headers: {
      "content-type": "application/json",
      ...(token ? { authorization: `Bearer ${token}` } : {}),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) throw new Error(`${method} ${path}: ${response.status} ${await response.text()}`);
  return response.status === 204 ? null : response.json();
}

async function seed() {
  const run = Date.now().toString(36);
  const people = [];
  for (let index = 0; index < PARTICIPANTS; index += 1) {
    const username = `pm${run}${index}`;
    const created = await api("POST", "auth/register", null, {
      username,
      // The display name is the account's name (ADR-0048): unique per run.
      display_name: username,
      email: `${username}@example.invalid`,
      password: PASSWORD,
      device_name: "perf-media",
    });
    people.push({ username, email: `${username}@example.invalid`, token: created.token, id: created.user.id });
  }
  const guild = await api("POST", "guilds", people[0].token, { name: `perfmedia ${run}` });
  const channel = await api("POST", `guilds/${guild.id}/channels`, people[0].token, {
    kind: "voice",
    name: `perf-voice-${run}`,
    parent_id: null,
  });
  const invite = await api("POST", `guilds/${guild.id}/invites`, people[0].token, {
    max_uses: null,
    expires_in_seconds: null,
  });
  for (const person of people.slice(1)) await api("POST", `invites/${invite.code}`, person.token);
  return { people, guild, channel };
}

// --- A minimal CDP client ---------------------------------------------------------------------

class Browser {
  constructor(socket) {
    this.socket = socket;
    this.nextId = 1;
    this.pending = new Map();
    socket.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.id && this.pending.has(message.id)) {
        const { resolve, reject } = this.pending.get(message.id);
        this.pending.delete(message.id);
        if (message.error) reject(new Error(JSON.stringify(message.error)));
        else resolve(message.result);
      }
    });
  }

  send(method, params = {}, sessionId) {
    const id = this.nextId++;
    this.socket.send(JSON.stringify({ id, method, params, sessionId }));
    return new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }));
  }
}

async function launchBrowser() {
  const profile = mkdtempSync(join(tmpdir(), "mellow-perf-chrome-"));
  const flags = [
    `--remote-debugging-port=${DEBUGGING_PORT}`,
    `--user-data-dir=${profile}`,
    "--use-fake-device-for-media-stream",
    "--use-fake-ui-for-media-stream",
    "--auto-accept-this-tab-capture",
    "--autoplay-policy=no-user-gesture-required",
    "--lang=en-US",
    "--no-first-run",
    "--window-size=1600,1000",
    ...(VIDEO_FILE ? [`--use-file-for-fake-video-capture=${VIDEO_FILE}`] : []),
    "about:blank",
  ];
  const child = spawn(CHROME, flags, { stdio: "ignore" });
  for (let attempt = 0; attempt < 100; attempt += 1) {
    try {
      const version = await (await fetch(`http://127.0.0.1:${DEBUGGING_PORT}/json/version`)).json();
      const socket = new WebSocket(version.webSocketDebuggerUrl);
      await new Promise((resolve, reject) => {
        socket.addEventListener("open", resolve, { once: true });
        socket.addEventListener("error", reject, { once: true });
      });
      return { browser: new Browser(socket), child, profile };
    } catch {
      await sleep(100);
    }
  }
  child.kill();
  throw new Error("chrome-headless-shell did not start");
}

// Recorded in every page before the client runs: peer connections, their state changes, the
// media prompts, and a getStats poller for the first audio packet and the first decoded picture.
const INSTRUMENTATION = `(() => {
  const perf = (window.__mellowPerf = { pcs: [], events: [] });
  const mark = (name, extra) => perf.events.push({ name, t: performance.timeOrigin + performance.now(), ...extra });
  perf.mark = mark;
  const Native = window.RTCPeerConnection;
  window.RTCPeerConnection = class extends Native {
    constructor(...parameters) {
      super(...parameters);
      perf.pcs.push(this);
      mark("pc-created");
      this.addEventListener("iceconnectionstatechange", () => mark("ice-" + this.iceConnectionState));
      this.addEventListener("connectionstatechange", () => mark("pc-" + this.connectionState));
    }
  };
  // Voice events on the gateway, both ways, by name only (never their content).
  const NativeSocket = window.WebSocket;
  const nameOf = (text) => {
    try {
      const frame = JSON.parse(text);
      return String(frame.d?.t ?? frame.t ?? frame.op ?? "?");
    } catch {
      return "binary";
    }
  };
  window.WebSocket = class extends NativeSocket {
    constructor(...parameters) {
      super(...parameters);
      this.addEventListener("message", (event) => {
        const name = typeof event.data === "string" ? nameOf(event.data) : "binary";
        // The layer list is no personal data: kept, so the timeline shows what was asked.
        const layers = name === "VOICE_VIDEO_LAYERS" ? " [" + JSON.parse(event.data).d.data.active.join(",") + "]" : "";
        if (/voice|VOICE/.test(name)) mark("ws-in " + name + layers);
      });
    }
    send(data) {
      const name = typeof data === "string" ? nameOf(data) : "binary";
      if (/voice|VOICE/.test(name)) mark("ws-out " + name);
      return super.send(data);
    }
  };
  for (const name of ["getUserMedia", "getDisplayMedia"]) {
    const original = navigator.mediaDevices[name].bind(navigator.mediaDevices);
    navigator.mediaDevices[name] = async (constraints) => {
      mark(name + "-start");
      const stream = await original(constraints);
      mark(name + "-end");
      return stream;
    };
  }
  perf.watch = () => {
    if (perf.watching) return;
    perf.watching = setInterval(async () => {
      for (const pc of perf.pcs) {
        const stats = await pc.getStats();
        stats.forEach((report) => {
          // The sender's bandwidth estimate, each time it moves by a fifth.
          if (report.type === "candidate-pair" && report.nominated && report.availableOutgoingBitrate) {
            const kbps = Math.round(report.availableOutgoingBitrate / 1000);
            if (!perf.lastEstimate || Math.abs(kbps - perf.lastEstimate) > perf.lastEstimate / 5) {
              perf.lastEstimate = kbps;
              mark("estimate " + kbps + " kbps");
            }
          }
          if (report.type === "outbound-rtp" && report.kind === "video" && report.framesEncoded > 0) {
            if (!perf.firstEncoded) {
              perf.firstEncoded = true;
              mark("first-video-encoded", { rid: report.rid });
            }
            // Each layer's first picture, and each time a paused layer starts again.
            const key = report.mid + ":" + report.rid;
            const previous = (perf.encodedByLayer ??= new Map()).get(key) ?? 0;
            if (report.framesEncoded > previous && (perf.layerIdle ??= new Map()).get(key) !== false) {
              mark("encoding " + report.rid);
              perf.layerIdle.set(key, false);
            } else if (report.framesEncoded === previous) {
              perf.idleTicks ??= new Map();
              const ticks = (perf.idleTicks.get(key) ?? 0) + 1;
              perf.idleTicks.set(key, ticks);
              if (ticks >= 25) perf.layerIdle.set(key, true); // half a second without a picture
            }
            if (report.framesEncoded > previous) perf.idleTicks?.set(key, 0);
            perf.encodedByLayer.set(key, report.framesEncoded);
          }
          if (report.type !== "inbound-rtp") return;
          if (report.kind === "video" && report.packetsReceived > 0 && !perf.seenVideoPacket?.has(report.mid)) {
            (perf.seenVideoPacket ??= new Set()).add(report.mid);
            mark("first-video-packet", { mid: report.mid });
          }
          if (report.kind === "audio" && report.packetsReceived > 0 && !perf.firstAudio) {
            perf.firstAudio = true;
            mark("first-audio-packet");
          }
          if (report.kind === "video" && report.framesDecoded > 0 && !perf.seenVideo?.has(report.mid)) {
            (perf.seenVideo ??= new Set()).add(report.mid);
            mark("first-video-frame", { mid: report.mid, width: report.frameWidth, height: report.frameHeight });
          }
          // Each picture size a stream reaches, first time only: the switch to the top layer.
          const size = report.kind === "video" && report.frameWidth ? report.mid + ":" + report.frameWidth + "x" + report.frameHeight : null;
          if (size && !perf.seenSizes?.has(size)) {
            (perf.seenSizes ??= new Set()).add(size);
            mark("video-size", { mid: report.mid, width: report.frameWidth, height: report.frameHeight });
          }
        });
      }
    }, 20);
  };
})();`;

async function openPage(browser, person) {
  const { browserContextId } = await browser.send("Target.createBrowserContext", { disposeOnDetach: true });
  const { targetId } = await browser.send("Target.createTarget", { url: "about:blank", browserContextId });
  const { sessionId } = await browser.send("Target.attachToTarget", { targetId, flatten: true });
  const page = {
    person,
    send: (method, params) => browser.send(method, params, sessionId),
    async evaluate(expression) {
      const result = await this.send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
      if (result.exceptionDetails) throw new Error(`${person.username}: ${JSON.stringify(result.exceptionDetails).slice(0, 400)}`);
      return result.result.value;
    },
    async screenshot(name) {
      const { data } = await this.send("Page.captureScreenshot", { format: "png" });
      writeFileSync(join(OUT, `${person.username}-${name}.png`), Buffer.from(data, "base64"));
    },
  };
  await page.send("Page.enable");
  await page.send("Runtime.enable");
  await page.send("Emulation.setDeviceMetricsOverride", { width: 1600, height: 1000, deviceScaleFactor: 1, mobile: false });
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: INSTRUMENTATION });
  await page.send("Page.navigate", { url: WEB });
  await waitFor(page, "document.readyState === 'complete'", 30_000);
  await page.evaluate(`fetch('/api/v1/auth/login', { method: 'POST', headers: { 'content-type': 'application/json', 'X-Mellow-Session-Transport': 'cookie' },
    body: JSON.stringify({ login: ${JSON.stringify(person.email)}, password: ${JSON.stringify(PASSWORD)}, device_name: 'perf-media' }) }).then((r) => r.status)`);
  await page.send("Page.navigate", { url: WEB });
  await waitFor(page, "document.readyState === 'complete'", 30_000);
  return page;
}

async function waitFor(page, expression, timeoutMilliseconds) {
  const deadline = Date.now() + timeoutMilliseconds;
  while (Date.now() < deadline) {
    try {
      if (await page.evaluate(`Boolean(${expression})`)) return;
    } catch {
      // The page is navigating.
    }
    await sleep(50);
  }
  await page.screenshot("timeout").catch(() => {});
  throw new Error(`${page.person.username}: timed out waiting for ${expression}`);
}

/** Clicks the first visible button whose accessible label or text contains `text`, marking `markName` first. */
function clickExpression(text, markName) {
  return `(() => {
    const wanted = ${JSON.stringify(text)};
    const candidates = [...document.querySelectorAll('button, [role="button"], a, [role="menuitem"]')]
      .filter((element) => ((element.getAttribute('aria-label') ?? '') + ' ' + (element.textContent ?? '')).includes(wanted))
      .filter((element) => element.getClientRects().length > 0);
    if (!candidates.length) return false;
    ${markName ? `window.__mellowPerf.mark(${JSON.stringify(markName)});` : ""}
    candidates[0].click();
    return true;
  })()`;
}

async function click(page, text, markName, timeoutMilliseconds = 20_000) {
  await waitFor(page, clickExpression(text, markName), timeoutMilliseconds);
}

const events = (page) => page.evaluate("window.__mellowPerf.events");
const since = (list, from, name) => {
  const start = list.find((event) => event.name === from);
  const end = list.find((event) => event.name === name && (!start || event.t >= start.t));
  return start && end ? Math.round(end.t - start.t) : null;
};

// --- Stats ------------------------------------------------------------------------------------

const STATS = `(async () => {
  const out = [];
  for (const pc of window.__mellowPerf.pcs) {
    const stats = await pc.getStats();
    const byId = new Map();
    stats.forEach((report) => byId.set(report.id, report));
    stats.forEach((report) => {
      if (report.type === 'inbound-rtp' || report.type === 'outbound-rtp') {
        const codec = byId.get(report.codecId)?.mimeType;
        out.push({ ...report, codec });
      }
      if (report.type === 'candidate-pair' && report.nominated && report.state === 'succeeded') out.push(report);
    });
  }
  return { at: performance.timeOrigin + performance.now(), reports: out };
})()`;

/** Rates and per-frame costs between two snapshots, one row per RTP stream. */
function summarize(first, second) {
  const seconds = (second.at - first.at) / 1000;
  const before = new Map(first.reports.map((report) => [report.id, report]));
  const rows = [];
  for (const report of second.reports) {
    const old = before.get(report.id) ?? {};
    const delta = (key) => (report[key] ?? 0) - (old[key] ?? 0);
    if (report.type === "candidate-pair") {
      rows.push({ type: "candidate-pair", rtt_ms: report.currentRoundTripTime * 1000 });
      continue;
    }
    const bytes = report.type === "inbound-rtp" ? delta("bytesReceived") : delta("bytesSent");
    const row = {
      type: report.type,
      kind: report.kind,
      mid: report.mid,
      rid: report.rid,
      codec: report.codec,
      kbps: Math.round((bytes * 8) / seconds / 1000),
    };
    if (report.kind === "audio" && report.type === "inbound-rtp") {
      const emitted = delta("jitterBufferEmittedCount");
      row.jitter_buffer_ms = emitted ? Math.round((delta("jitterBufferDelay") / emitted) * 1000) : null;
      row.jitter_buffer_target_ms = emitted ? Math.round((delta("jitterBufferTargetDelay") / emitted) * 1000) : null;
      const samples = delta("totalSamplesReceived");
      row.concealed_percent = samples ? +((delta("concealedSamples") / samples) * 100).toFixed(2) : null;
      row.packets_lost = delta("packetsLost");
      row.jitter_ms = Math.round((report.jitter ?? 0) * 1000);
      if (!samples && !bytes) continue; // an unused receive slot
    }
    if (report.kind === "video") {
      if (!bytes) continue;
      row.width = report.frameWidth;
      row.height = report.frameHeight;
      row.fps = report.framesPerSecond;
      if (report.type === "inbound-rtp") {
        const frames = delta("framesDecoded");
        row.decode_ms_per_frame = frames ? +((delta("totalDecodeTime") / frames) * 1000).toFixed(2) : null;
        const emitted = delta("jitterBufferEmittedCount");
        row.jitter_buffer_ms = emitted ? Math.round((delta("jitterBufferDelay") / emitted) * 1000) : null;
        row.decoder = report.decoderImplementation;
        row.power_efficient = report.powerEfficientDecoder;
        row.frames_dropped = delta("framesDropped");
        row.freezes = delta("freezeCount");
        row.packets_lost = delta("packetsLost");
        row.keyframes = delta("keyFramesDecoded");
      } else {
        const frames = delta("framesEncoded");
        row.encode_ms_per_frame = frames ? +((delta("totalEncodeTime") / frames) * 1000).toFixed(2) : null;
        row.encoder = report.encoderImplementation;
        row.power_efficient = report.powerEfficientEncoder;
        row.quality_limitation = report.qualityLimitationReason;
        row.target_kbps = report.targetBitrate ? Math.round(report.targetBitrate / 1000) : null;
      }
    }
    rows.push(row);
  }
  return rows;
}

async function cpuSnapshot(browser) {
  const { processInfo } = await browser.send("SystemInfo.getProcessInfo");
  return { at: Date.now(), processInfo };
}

function cpuPercent(first, second) {
  const seconds = (second.at - first.at) / 1000;
  const totals = {};
  const before = new Map(first.processInfo.map((process) => [process.id, process.cpuTime]));
  for (const process of second.processInfo) {
    const used = process.cpuTime - (before.get(process.id) ?? 0);
    totals[process.type] = (totals[process.type] ?? 0) + used;
  }
  return Object.fromEntries(Object.entries(totals).map(([type, used]) => [type, +((used / seconds) * 100).toFixed(1)]));
}

async function measureWindow(browser, pages, label) {
  const firstCpu = await cpuSnapshot(browser);
  const firsts = await Promise.all(pages.map((page) => page.evaluate(STATS)));
  await sleep(STEADY_SECONDS * 1000);
  const seconds = await Promise.all(pages.map((page) => page.evaluate(STATS)));
  const secondCpu = await cpuSnapshot(browser);
  return {
    phase: label,
    seconds: STEADY_SECONDS,
    browser_cpu_percent_of_one_core: cpuPercent(firstCpu, secondCpu),
    participants: pages.map((page, index) => ({
      who: index,
      streams: summarize(firsts[index], seconds[index]),
    })),
  };
}

// --- The call ---------------------------------------------------------------------------------

async function main() {
  const { people, guild, channel } = await seed();
  const { browser, child, profile } = await launchBrowser();
  const report = { participants: PARTICIPANTS, web: WEB, video_file: VIDEO_FILE ?? "Chromium's fake device", joins: [], phases: [] };
  try {
    const pages = [];
    for (const person of people) pages.push(await openPage(browser, person));
    for (const page of pages) {
      await click(page, guild.name, null, 30_000);
      await page.evaluate("window.__mellowPerf.watch()");
      await click(page, channel.name, "join-click");
      await waitFor(page, "window.__mellowPerf.events.some((event) => event.name === 'ice-connected')", 20_000);
      await sleep(1500);
    }
    // Everyone hears someone once the second person is in: the first audio packet of each.
    await Promise.all(pages.map((page) => waitFor(page, "window.__mellowPerf.firstAudio", 20_000)));
    for (const page of pages) {
      const list = await events(page);
      report.joins.push({
        who: page.person.username,
        click_to_microphone_ms: since(list, "join-click", "getUserMedia-end"),
        click_to_peer_connection_ms: since(list, "join-click", "pc-created"),
        click_to_ice_connected_ms: since(list, "join-click", "ice-connected"),
        click_to_dtls_connected_ms: since(list, "join-click", "pc-connected"),
        click_to_first_audio_packet_ms: since(list, "join-click", "first-audio-packet"),
      });
    }
    await pages[0].screenshot("joined");
    report.phases.push(await measureWindow(browser, pages, "voice only"));

    // A screen share, watched by everyone else.
    await click(pages[0], "Share your screen", "share-click");
    const sharer = pages[0].person;
    for (const page of pages.slice(1)) {
      await click(page, `Watch ${sharer.username}'s screen`, "watch-click", 20_000);
    }
    await Promise.all(pages.slice(1).map((page) => waitFor(page, "window.__mellowPerf.seenVideo?.size > 0", 20_000)));
    await sleep(9000);
    // Every page runs in one browser: their clocks (time origin + now) agree.
    const shareEvents = await events(pages[0]);
    const at = (list, name) => list.find((event) => event.name === name);
    const shareClick = at(shareEvents, "share-click");
    const relative = (event) => (event ? Math.round(event.t - shareClick.t) : null);
    report.screen_share = {
      sharer: sharer.username,
      sharer_ms_after_click: {
        capture_granted: relative(at(shareEvents, "getDisplayMedia-end")),
        first_frame_encoded: relative(at(shareEvents, "first-video-encoded")),
      },
      sharer_timeline: shareEvents
        .filter((event) => event.t >= shareClick.t && event.t <= shareClick.t + 10000)
        .map((event) => `${relative(event)} ${event.name}`),
      watchers: [],
    };
    for (const page of pages.slice(1)) {
      const list = await events(page);
      const firstFrame = at(list, "first-video-frame");
      const largest = list
        .filter((event) => event.name === "video-size")
        .reduce((best, event) => (!best || event.width > best.width ? event : best), null);
      report.screen_share.watchers.push({
        ms_after_share_click: {
          watch_click: relative(at(list, "watch-click")),
          first_video_packet: relative(at(list, "first-video-packet")),
          first_frame_decoded: relative(firstFrame),
          largest_size_reached: relative(largest),
        },
        first_frame: firstFrame ? `${firstFrame.width}x${firstFrame.height}` : null,
        largest_size: largest ? `${largest.width}x${largest.height}` : null,
        // What crossed the gateway and the peer connection meanwhile (names only).
        timeline: list
          .filter((event) => event.t >= shareClick.t && event.t <= shareClick.t + 10000)
          .map((event) => `${relative(event)} ${event.name}${event.width ? ` ${event.width}x${event.height}` : ""}`),
      });
    }
    await pages[1].screenshot("watching");
    report.phases.push(await measureWindow(browser, pages, "screen shared and watched"));

    // A camera too, from the second person.
    await click(pages[1], "Turn on camera", "camera-click");
    await sleep(4000);
    await pages[0].screenshot("camera");
    report.phases.push(await measureWindow(browser, pages, "screen and one camera"));
  } finally {
    writeFileSync(join(OUT, "web-call.json"), JSON.stringify(report, null, 2));
    console.log(JSON.stringify(report, null, 2));
    await browser.send("Browser.close").catch(() => {});
    child.kill();
    await sleep(500);
    rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  }
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
