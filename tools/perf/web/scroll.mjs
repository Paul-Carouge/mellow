// Scroll smoothness through the whole history of the big channel: trusted wheel events (CDP
// Input.dispatchMouseEvent) from the newest message up to the history start (older pages load on
// the way), then back down to the newest. Frame intervals from requestAnimationFrame, long tasks and
// long animation frames from PerformanceObserver. Desktop at CPU ×1 and ×4, phone at CPU ×4.
//
//   node tools/perf/web/scroll.mjs [--runs=5] [--only=desktop1,desktop4,mobile4] [--without-row-hover]
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { argument, collectGarbage, emulate, evaluate, launch, openSignedIn, OUT, percentile, readSeed, sleep, summary } from "./lib.mjs";

const RUNS = Number(argument("runs", 5));
// Diagnostic: rows ignore the pointer, so no hover bar is built while rows pass under it.
const WITHOUT_ROW_HOVER = process.argv.includes("--without-row-hover");
const ONLY = argument("only", "").split(",").filter(Boolean);
const WHEEL_DELTA_PIXELS = 100;
const WHEEL_INTERVAL_MILLISECONDS = 16;
const MAXIMUM_SCROLL_MILLISECONDS = 120000;
const FRAME_BUDGET_MILLISECONDS = 1000 / 60;
const seed = readSeed();

const RECORDER = `(() => {
  const state = { frames: [], longTasks: [], longFrames: [] };
  let last = 0;
  const tick = (time) => { if (last) state.frames.push(time - last); last = time; if (!state.stopped) requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
  new PerformanceObserver((list) => { for (const entry of list.getEntries()) state.longTasks.push(entry.duration); }).observe({ type: "longtask" });
  new PerformanceObserver((list) => { for (const entry of list.getEntries()) state.longFrames.push({ duration: entry.duration, blocking: entry.blockingDuration }); }).observe({ type: "long-animation-frame" });
  window.__scrollRecorder = state;
})()`;

const VIEWPORT = `[...document.querySelectorAll('ol[aria-label]')].map((list) => list.closest('.overflow-y-auto')).find(Boolean)`;

async function wheelUntil(session, deltaY, isDone) {
  const box = await evaluate(session, `(() => { const box = ${VIEWPORT}.getBoundingClientRect(); return { x: box.x + box.width / 2, y: box.y + box.height / 2 }; })()`);
  const started = Date.now();
  let wheelEvents = 0;
  while (Date.now() - started < MAXIMUM_SCROLL_MILLISECONDS) {
    await session.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: box.x, y: box.y, deltaX: 0, deltaY });
    wheelEvents++;
    if (wheelEvents % 10 === 0 && (await evaluate(session, isDone))) break;
    await sleep(WHEEL_INTERVAL_MILLISECONDS);
  }
  return { wheelEvents, milliseconds: Date.now() - started };
}

async function measure(deviceName, cpu) {
  const session = await launch();
  try {
    await emulate(session, deviceName, { cpu: 1 });
    await openSignedIn(session, seed.users[0].token);
    await sleep(2000);
    await session.send("Emulation.setCPUThrottlingRate", { rate: cpu });
    if (WITHOUT_ROW_HOVER) {
      await evaluate(session, "document.head.append(Object.assign(document.createElement('style'), { textContent: '[data-row-key] { pointer-events: none }' })); true");
    }
    await evaluate(session, RECORDER);
    // The history start (its hero section) is shown once the oldest page is loaded.
    const atStart = `(() => { const viewport = ${VIEWPORT}; return viewport.scrollTop < 2 && !!viewport.querySelector('section[aria-label]'); })()`;
    const up = await wheelUntil(session, -WHEEL_DELTA_PIXELS, atStart);
    const messagesLoaded = await evaluate(session, "document.querySelectorAll('[data-row-key]').length");
    const atEnd = `(() => { const viewport = ${VIEWPORT}; return viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight < 2; })()`;
    const down = await wheelUntil(session, WHEEL_DELTA_PIXELS, atEnd);
    const recorded = await evaluate(session, "(() => { window.__scrollRecorder.stopped = true; return window.__scrollRecorder; })()");
    const frames = recorded.frames;
    await collectGarbage(session);
    const { usedSize } = await session.send("Runtime.getHeapUsage");
    return {
      heapAfterGcMiB: usedSize / 1048576,
      upMs: up.milliseconds,
      downMs: down.milliseconds,
      messagesLoaded,
      domNodes: await evaluate(session, "document.getElementsByTagName('*').length"),
      frames: frames.length,
      p50: percentile(frames, 0.5),
      p95: percentile(frames, 0.95),
      p99: percentile(frames, 0.99),
      max: Math.max(...frames),
      over16: frames.filter((interval) => interval > FRAME_BUDGET_MILLISECONDS + 1).length,
      over33: frames.filter((interval) => interval > 2 * FRAME_BUDGET_MILLISECONDS + 1).length,
      longTasks: recorded.longTasks.length,
      longTaskMs: recorded.longTasks.reduce((sum, value) => sum + value, 0),
      longFrames: recorded.longFrames.length,
      blockingMs: recorded.longFrames.reduce((sum, frame) => sum + frame.blocking, 0),
    };
  } finally {
    await session.close();
  }
}

const CASES = [
  { name: "desktop CPU ×1", device: "desktop", cpu: 1 },
  { name: "desktop CPU ×4", device: "desktop", cpu: 4 },
  { name: "phone CPU ×4", device: "mobile", cpu: 4 },
].filter((testCase) => ONLY.length === 0 || ONLY.includes(`${testCase.device}${testCase.cpu}`));
const results = {};
for (const testCase of CASES) {
  results[testCase.name] = [];
  for (let run = 1; run <= RUNS; run++) {
    const result = await measure(testCase.device, testCase.cpu);
    results[testCase.name].push(result);
    console.log(testCase.name, run, JSON.stringify(result));
  }
}
const columns = ["heapAfterGcMiB", "frames", "p50", "p95", "p99", "max", "over16", "over33", "longTasks", "longTaskMs", "blockingMs", "messagesLoaded", "domNodes", "upMs", "downMs"];
const table = [`| case | ${columns.join(" | ")} |`, `|---|${columns.map(() => "---").join("|")}|`];
for (const [name, runs] of Object.entries(results)) {
  table.push(`| ${name} | ${columns.map((column) => summary(runs.map((run) => run[column]), ["p50", "p95", "p99", "max"].includes(column) ? 1 : 0)).join(" | ")} |`);
}
console.log(`\nScroll through the whole history, ${RUNS} runs, median (min–max); frame intervals in ms:\n${table.join("\n")}`);
writeFileSync(join(OUT, "scroll.json"), JSON.stringify(results, null, 2));
