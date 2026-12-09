// Cost of the visible animations and of doing nothing.
//  - Idle: the signed-in shell left alone for --idle-seconds after it settled: main-thread task,
//    script, style and layout time (Performance.getMetrics deltas), style recalcs and layouts,
//    requestAnimationFrame callbacks and timers fired (counted by an init script), frames the
//    compositor produced (rAF loop of our own excluded: counted from a trace's DrawFrame events).
//  - Animations: per animated action, the 700 ms after the input: frames seen, frame interval max
//    and p95, main-thread ms per frame, long animation frames.
// Desktop (CPU ×1) and phone (CPU ×4), --runs runs each.
//
//   node tools/perf/web/animations.mjs [--runs=5] [--idle-seconds=60]
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { activateNamed, argument, centerOf, click, closeNavigator, emulate, evaluate, launch, openChannel, openSignedIn, OUT, percentile, pressKey, noteOpenSurfaces, readSeed, sleep, summary, waitForNewSurface, waitForSurfaceClosed, tap, waitFor } from "./lib.mjs";

const RUNS = Number(argument("runs", 5));
const IDLE_SECONDS = Number(argument("idle-seconds", 60));
const ANIMATION_WINDOW_MILLISECONDS = 700;
const seed = readSeed();

// Counts what the page schedules, without changing it: rAF callbacks, timers, intervals.
const COUNTERS = `(() => {
  const counts = { animationFrames: 0, timeouts: 0, intervalsFired: 0, intervalsCreated: 0 };
  const originalFrame = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (callback) => originalFrame((time) => { if (!window.__measuring) counts.animationFrames++; callback(time); });
  const originalTimeout = window.setTimeout.bind(window);
  window.setTimeout = (callback, ...rest) => originalTimeout((...args) => { counts.timeouts++; return typeof callback === "function" ? callback(...args) : undefined; }, ...rest);
  const originalInterval = window.setInterval.bind(window);
  window.setInterval = (callback, ...rest) => { counts.intervalsCreated++; return originalInterval((...args) => { counts.intervalsFired++; return typeof callback === "function" ? callback(...args) : undefined; }, ...rest); };
  window.__counts = counts;
})()`;

async function metricsNow(session) {
  const { metrics } = await session.send("Performance.getMetrics");
  return Object.fromEntries(metrics.map((entry) => [entry.name, entry.value]));
}

async function countDrawnFrames(session, milliseconds) {
  const events = [];
  const stop = session.on(({ method, params }) => {
    if (method === "Tracing.dataCollected") events.push(...params.value);
  });
  await session.send("Tracing.start", { categories: "devtools.timeline,disabled-by-default-devtools.timeline.frame", transferMode: "ReportEvents" });
  await sleep(milliseconds);
  const complete = session.once("Tracing.tracingComplete");
  await session.send("Tracing.end");
  await complete;
  stop();
  return {
    drawFrames: events.filter((event) => event.name === "DrawFrame").length,
    paints: events.filter((event) => event.name === "Paint").length,
    functionCalls: events.filter((event) => event.name === "FunctionCall").length,
    timerFires: events.filter((event) => event.name === "TimerFire").length,
    animationFrameFires: events.filter((event) => event.name === "FireAnimationFrame").length,
  };
}

/** Frames in the window after `act`, measured by a rAF loop the counters above do not count. */
async function animationCost(session, act) {
  await evaluate(session, `(() => { window.__measuring = true; const state = window.__frames = { intervals: [], longFrames: [] }; let last = 0;
    const tick = (time) => { if (last) state.intervals.push(time - last); last = time; if (!state.stop) requestAnimationFrame(tick); }; requestAnimationFrame(tick);
    state.observer = new PerformanceObserver((list) => { for (const entry of list.getEntries()) state.longFrames.push(entry.duration); }); state.observer.observe({ type: "long-animation-frame" }); })()`);
  await sleep(100);
  const before = await metricsNow(session);
  await act();
  await sleep(ANIMATION_WINDOW_MILLISECONDS);
  const after = await metricsNow(session);
  const frames = await evaluate(session, "(() => { const state = window.__frames; state.stop = true; state.observer.disconnect(); window.__measuring = false; return { intervals: state.intervals, longFrames: state.longFrames }; })()");
  const count = Math.max(1, frames.intervals.length);
  return {
    frames: frames.intervals.length,
    maxIntervalMs: Math.max(...frames.intervals),
    p95IntervalMs: percentile(frames.intervals, 0.95),
    mainThreadMsPerFrame: ((after.TaskDuration - before.TaskDuration) * 1000) / count,
    styleMs: (after.RecalcStyleDuration - before.RecalcStyleDuration) * 1000,
    layoutMs: (after.LayoutDuration - before.LayoutDuration) * 1000,
    longFrames: frames.longFrames.length,
  };
}

async function activate(session, device, elementExpression) {
  const point = await centerOf(session, elementExpression);
  if (!point) throw new Error(`not found: ${elementExpression}`);
  if (device === "mobile") await tap(session, point);
  else await click(session, point);
}

const BUTTON_LABELLED = (label) => `[...document.querySelectorAll('button')].find((button) => button.getAttribute('aria-label') === ${JSON.stringify(label)})`;

async function measure(device) {
  const session = await launch();
  try {
    await session.send("Page.enable");
    await session.send("Page.addScriptToEvaluateOnNewDocument", { source: COUNTERS });
    await emulate(session, device);
    await openSignedIn(session, seed.users[0].token);
    await sleep(5000);
    await session.send("Performance.enable");

    // Idle.
    const countsBefore = await evaluate(session, "({ ...window.__counts })");
    const before = await metricsNow(session);
    const traceSeconds = Math.min(10, IDLE_SECONDS);
    const traced = await countDrawnFrames(session, traceSeconds * 1000);
    await sleep((IDLE_SECONDS - traceSeconds) * 1000);
    const after = await metricsNow(session);
    const countsAfter = await evaluate(session, "({ ...window.__counts })");
    const idle = {
      taskMs: (after.TaskDuration - before.TaskDuration) * 1000,
      scriptMs: (after.ScriptDuration - before.ScriptDuration) * 1000,
      styleMs: (after.RecalcStyleDuration - before.RecalcStyleDuration) * 1000,
      layoutMs: (after.LayoutDuration - before.LayoutDuration) * 1000,
      recalcStyles: after.RecalcStyleCount - before.RecalcStyleCount,
      layouts: after.LayoutCount - before.LayoutCount,
      animationFrames: countsAfter.animationFrames - countsBefore.animationFrames,
      timeouts: countsAfter.timeouts - countsBefore.timeouts,
      intervalsFired: countsAfter.intervalsFired - countsBefore.intervalsFired,
      intervalsCreatedSinceStart: countsAfter.intervalsCreated,
      runningAnimations: await evaluate(session, "document.getAnimations().filter((animation) => animation.playState === 'running').length"),
      animationNames: await evaluate(session, "[...new Set(document.getAnimations().map((animation) => animation.animationName ?? animation.transitionProperty))].join(' ')"),
      [`drawFramesIn${traceSeconds}s`]: traced.drawFrames,
      [`paintsIn${traceSeconds}s`]: traced.paints,
    };

    // Animated actions.
    const animations = {};
    if (device === "mobile") {
      await noteOpenSurfaces(session);
      animations["open navigator"] = await animationCost(session, () => activate(session, device, BUTTON_LABELLED("Open servers and channels")));
    }
    await noteOpenSurfaces(session);
    animations["open user settings"] = await animationCost(session, () => activateNamed(session, "User settings", device));
    await waitForNewSurface(session);
    animations["close user settings"] = await animationCost(session, () => pressKey(session, "Escape"));
    await waitForSurfaceClosed(session);
    if (device === "mobile") animations["close navigator"] = await animationCost(session, () => closeNavigator(session));
    if (device === "desktop") {
      await noteOpenSurfaces(session);
      animations["open emoji picker"] = await animationCost(session, () => activate(session, device, BUTTON_LABELLED("Choose an emoji")));
      await waitForNewSurface(session);
      animations["close emoji picker"] = await animationCost(session, () => pressKey(session, "Escape"));
      await waitForSurfaceClosed(session);
    }
    animations["switch channel"] = await animationCost(session, () => openChannel(session, "bavardage", device));
    animations["switch back"] = await animationCost(session, () => openChannel(session, "general", device));
    return { idle, animations };
  } finally {
    await session.close();
  }
}

const results = {};
for (const device of ["desktop", "mobile"]) {
  results[device] = [];
  for (let run = 1; run <= RUNS; run++) {
    const result = await measure(device);
    results[device].push(result);
    console.log(device, run, JSON.stringify(result.idle));
  }
}

const lines = [];
for (const [device, runs] of Object.entries(results)) {
  lines.push(`### ${device} (CPU ×${device === "mobile" ? 4 : 1}), ${RUNS} runs, median (min–max)`, "", `Idle ${IDLE_SECONDS} s:`, "| metric | value |", "|---|---|");
  for (const key of Object.keys(runs[0].idle).filter((name) => typeof runs[0].idle[name] === "number")) {
    lines.push(`| ${key} | ${summary(runs.map((run) => run.idle[key]), key.endsWith("Ms") ? 1 : 0)} |`);
  }
  lines.push(`| animations present (per run) | ${runs.map((run) => run.idle.animationNames ?? "").join(" / ")} |`);
  lines.push("", "Animations (700 ms after the input):", "| action | frames | max interval ms | p95 interval ms | main thread ms/frame | style ms | layout ms | long frames |", "|---|---|---|---|---|---|---|---|");
  for (const action of Object.keys(runs[0].animations)) {
    const pick = (key, digits = 1) => summary(runs.map((run) => run.animations[action]?.[key]), digits);
    lines.push(`| ${action} | ${pick("frames", 0)} | ${pick("maxIntervalMs")} | ${pick("p95IntervalMs")} | ${pick("mainThreadMsPerFrame", 2)} | ${pick("styleMs")} | ${pick("layoutMs")} | ${pick("longFrames", 0)} |`);
  }
  lines.push("");
}
const report = lines.join("\n");
console.log(`\n${report}`);
writeFileSync(join(OUT, "animations.md"), report);
writeFileSync(join(OUT, "animations.json"), JSON.stringify(results, null, 2));
