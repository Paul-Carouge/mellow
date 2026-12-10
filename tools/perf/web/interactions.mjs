// Interaction latency (INP) of a scripted session on the signed-in shell, desktop (CPU ×1) and
// phone (CPU ×4, touch): switch channel ×3, open and close User settings, open and close the
// message menu (right click / long press), type 20 characters in the composer, open and close
// the emoji picker. Event Timing entries (PerformanceObserver type "event", durationThreshold 16)
// are grouped by interactionId; an interaction under 16 ms leaves no entry and counts as < 16.
// INP = the longest interaction (fewer than 50 interactions). Trusted input through CDP.
//
//   node tools/perf/web/interactions.mjs [--runs=5]
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { activateNamed, argument, centerOf, click, closeNavigator, emulate, evaluate, launch, openChannel, openSignedIn, OUT, pressKey, noteOpenSurfaces, readSeed, sleep, summary, waitForNewSurface, waitForSurfaceClosed, tap, typeText, waitFor } from "./lib.mjs";

const RUNS = Number(argument("runs", 5));
const seed = readSeed();

const OBSERVER = `(() => {
  window.__events = [];
  new PerformanceObserver((list) => {
    for (const entry of list.getEntries()) {
      window.__events.push({ name: entry.name, interactionId: entry.interactionId, startTime: entry.startTime, duration: entry.duration,
        inputDelay: entry.processingStart - entry.startTime, processing: entry.processingEnd - entry.processingStart,
        presentation: entry.startTime + entry.duration - entry.processingEnd });
    }
  }).observe({ type: "event", durationThreshold: 16, buffered: true });
})()`;

const LAST_MESSAGE = `[...document.querySelectorAll('[data-row-key]')].at(-1)`;
const COMPOSER = `document.querySelector('textarea[aria-label^="Message"]')`;
const BUTTON_LABELLED = (label) => `[...document.querySelectorAll('button')].find((button) => button.getAttribute('aria-label') === ${JSON.stringify(label)} && button.getBoundingClientRect().width > 0)`;

async function press(session, device, elementExpression) {
  const point = await centerOf(session, elementExpression);
  if (!point) throw new Error(`not found: ${elementExpression}`);
  if (device === "mobile") await tap(session, point);
  else await click(session, point);
}

async function scenario(session, device) {
  const actions = [];
  const step = async (label, act) => {
    const from = await evaluate(session, "performance.now()");
    await act();
    await sleep(300);
    actions.push({ label, from, to: await evaluate(session, "performance.now()") });
  };
  await step("switch channel → bavardage", () => openChannel(session, "bavardage", device));
  await step("switch channel → rust", () => openChannel(session, "rust", device));
  await step("switch channel → general", () => openChannel(session, "general", device));
  await step("open User settings", async () => {
    await activateNamed(session, "User settings", device, () => noteOpenSurfaces(session));
    await waitForNewSurface(session);
  });
  await step("close User settings (Escape)", async () => {
    await pressKey(session, "Escape");
    await waitForSurfaceClosed(session);
  });
  if (device === "mobile") await step("close navigator (Escape)", () => closeNavigator(session));
  await step("open message menu", async () => {
    const point = await centerOf(session, LAST_MESSAGE);
    await noteOpenSurfaces(session);
    if (device === "mobile") await tap(session, point, 600);
    else await click(session, point, "right");
    await waitForNewSurface(session);
  });
  await step("close message menu (Escape)", async () => {
    await pressKey(session, "Escape");
    await waitForSurfaceClosed(session);
  });
  await step("focus composer", () => press(session, device, COMPOSER));
  await step("type 20 characters", () => typeText(session, "Bonjour, ça mesure !", 60));
  await step("open emoji picker", async () => {
    await noteOpenSurfaces(session);
    await press(session, device, BUTTON_LABELLED("Choose an emoji"));
    await waitForNewSurface(session);
  });
  await step("close emoji picker (Escape)", async () => {
    await pressKey(session, "Escape");
    await waitForSurfaceClosed(session);
  });
  // Leave no draft behind for the next run.
  await press(session, device, COMPOSER);
  await evaluate(session, `(() => { const field = ${COMPOSER}; field.select(); return true; })()`);
  await pressKey(session, "Backspace");
  return actions;
}

async function measure(device) {
  const session = await launch();
  try {
    await session.send("Page.enable");
    await session.send("Page.addScriptToEvaluateOnNewDocument", { source: OBSERVER });
    await emulate(session, device, { cpu: 1 });
    await openSignedIn(session, seed.users[0].token);
    await sleep(3000);
    await session.send("Emulation.setCPUThrottlingRate", { rate: device === "mobile" ? 4 : 1 });
    await evaluate(session, "window.__events.length = 0");
    const actions = await scenario(session, device).catch(async (error) => {
      const { data } = await session.send("Page.captureScreenshot", { format: "png" });
      writeFileSync(join(OUT, `interactions-failure-${device}.png`), Buffer.from(data, "base64"));
      throw error;
    });
    await sleep(500);
    const events = await evaluate(session, "window.__events");
    const interactions = new Map();
    for (const event of events.filter((entry) => entry.interactionId > 0)) {
      const known = interactions.get(event.interactionId);
      if (!known || event.duration > known.duration) interactions.set(event.interactionId, event);
    }
    const perAction = {};
    for (const action of actions) {
      const inside = [...interactions.values()].filter((event) => event.startTime >= action.from && event.startTime <= action.to);
      const worst = inside.sort((a, b) => b.duration - a.duration)[0];
      perAction[action.label] = worst ? { duration: worst.duration, name: worst.name, inputDelay: worst.inputDelay, processing: worst.processing, presentation: worst.presentation, count: inside.length } : { duration: 0, count: 0 };
    }
    const inp = Math.max(0, ...[...interactions.values()].map((event) => event.duration));
    // Input delay + processing only: the page's own main-thread work, without the wait for the
    // headless shell's next presented frame (which it produces irregularly under CPU throttling).
    const inpMainThread = Math.max(0, ...events.filter((entry) => entry.interactionId > 0).map((entry) => entry.inputDelay + entry.processing));
    return { inp, inpMainThread, interactionsOver16: interactions.size, perAction };
  } finally {
    await session.close();
  }
}

/** The headless shell's own floor: a button that does nothing, on an empty page. */
async function floor(device) {
  const session = await launch();
  try {
    await session.send("Page.enable");
    await session.send("Page.addScriptToEvaluateOnNewDocument", { source: OBSERVER });
    await emulate(session, device);
    await session.send("Page.navigate", { url: "data:text/html,<button style='width:200px;height:80px'>no-op</button>" });
    await sleep(1000);
    for (let index = 0; index < 5; index++) {
      await press(session, device, "document.querySelector('button')");
      await sleep(300);
    }
    const events = await evaluate(session, "window.__events.filter((entry) => entry.interactionId > 0).map((entry) => entry.duration)");
    return events.length ? Math.max(...events) : 0;
  } finally {
    await session.close();
  }
}

const results = {};
for (const device of ["desktop", "mobile"]) {
  console.log(device, "floor (no-op button, longest of 5 taps; 0 = under 16 ms):", await floor(device), "ms");
  results[device] = [];
  for (let run = 1; run <= RUNS; run++) {
    const result = await measure(device);
    results[device].push(result);
    console.log(device, run, JSON.stringify({ inp: result.inp, inpMainThread: Math.round(result.inpMainThread), perAction: Object.fromEntries(Object.entries(result.perAction).map(([label, value]) => [label, Math.round(value.duration)])) }));
  }
}
const lines = [];
for (const [device, runs] of Object.entries(results)) {
  lines.push(`### ${device} (CPU ×${device === "mobile" ? 4 : 1}), ${RUNS} runs, median (min–max), ms (0 = under 16 ms)`, "", `INP: ${summary(runs.map((run) => run.inp))} ms; main-thread part (input delay + processing, worst event): ${summary(runs.map((run) => run.inpMainThread))} ms; interactions over 16 ms per run: ${summary(runs.map((run) => run.interactionsOver16))}`, "", "| action | longest interaction | input delay | processing | presentation | slowest event |", "|---|---|---|---|---|---|");
  for (const label of Object.keys(runs[0].perAction)) {
    const pick = (key) => summary(runs.map((run) => run.perAction[label]?.[key] ?? 0));
    const names = [...new Set(runs.map((run) => run.perAction[label]?.name).filter(Boolean))].join(", ");
    lines.push(`| ${label} | ${pick("duration")} | ${pick("inputDelay")} | ${pick("processing")} | ${pick("presentation")} | ${names} |`);
  }
  lines.push("");
}
const report = lines.join("\n");
console.log(`\n${report}`);
writeFileSync(join(OUT, "interactions.md"), report);
writeFileSync(join(OUT, "interactions.json"), JSON.stringify(results, null, 2));
