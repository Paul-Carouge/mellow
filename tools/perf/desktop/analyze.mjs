// Reads a perf-probe file (and the injections input.ps1 logged) and prints a JSON summary.
//   node analyze.mjs <probe.jsonl> [--inputs <inputs.jsonl>] [--from <ms>] [--to <ms>]
//                    [--between <inject name> <inject name>] [--process-start-unix-ms <ms>]
// Times are milliseconds since the probe's origin (the first line of `main`). "present" is when
// GPUI handed the frame to DirectX (Present returned), not when the display showed it.
import { readFileSync } from "node:fs";

const [probePath] = process.argv.slice(2);
if (!probePath) throw new Error("usage: node analyze.mjs <probe.jsonl> [--inputs file] [--from ms] [--to ms]");
const option = (name) => {
  const index = process.argv.indexOf(`--${name}`);
  return index > 0 ? process.argv[index + 1] : undefined;
};
const readLines = (path) =>
  readFileSync(path, "utf8")
    .split(/\r?\n/)
    .filter((line) => line.trim())
    .map((line) => JSON.parse(line.replace(/^﻿/, "")));

const events = readLines(probePath);
const origin = events.find((event) => event.t === "origin");
const marks = Object.fromEntries(events.filter((event) => event.t === "mark").map((event) => [event.name, event.at]));
const of = (type) => events.filter((event) => event.t === type);
const draws = of("draw");
const presents = of("present");
const inputs = of("input");
const round = (value, digits = 2) => (value === undefined || value === null ? null : Number(value.toFixed(digits)));
const percentile = (sorted, p) => (sorted.length ? sorted[Math.min(sorted.length - 1, Math.ceil((p / 100) * sorted.length) - 1)] : null);

function frameStats(from, to) {
  const inWindow = draws.filter((draw) => draw.at >= from && draw.at <= to);
  const durations = inWindow.map((draw) => draw.dur).sort((a, b) => a - b);
  const refresh = inWindow.find((draw) => draw.refresh)?.refresh ?? null;
  const budget = Number(option("budget") ?? refresh ?? 1000 / 60);
  const presented = presents.filter((present) => present.at >= from && present.at <= to);
  const intervals = presented.slice(1).map((present, i) => present.at - presented[i].at).sort((a, b) => a - b);
  const mean = (key) => (inWindow.length ? inWindow.reduce((sum, draw) => sum + draw[key], 0) / inWindow.length : null);
  return {
    window_ms: round(to - from, 0),
    draws: inWindow.length,
    presents: presented.length,
    draws_per_s: round((inWindow.length * 1000) / Math.max(1, to - from), 2),
    draw_ms: {
      p50: round(percentile(durations, 50)),
      p95: round(percentile(durations, 95)),
      p99: round(percentile(durations, 99)),
      max: round(durations.at(-1)),
    },
    mean_phases_ms: { layout: round(mean("layout")), prepaint: round(mean("prepaint")), paint: round(mean("paint")) },
    refresh_interval_ms: refresh,
    budget_ms: round(budget),
    draws_over_budget: durations.filter((duration) => duration > budget).length,
    present_interval_ms: { p50: round(percentile(intervals, 50)), p95: round(percentile(intervals, 95)), max: round(intervals.at(-1)) },
    tasks_over_1ms: events
      .filter((event) => event.t === "task" && event.at >= from && event.at <= to && event.dur >= 1)
      .sort((a, b) => b.dur - a.dur)
      .slice(0, 8)
      .map((task) => ({ at: round(task.at, 0), dur: round(task.dur), loc: task.loc })),
    slowest_views: Object.values(
      events
        .filter((event) => event.t === "view" && event.at >= from && event.at <= to)
        .reduce((by, view) => {
          const key = `${view.name} ${view.phase}`;
          by[key] ??= { view: key, count: 0, total_ms: 0, max_ms: 0 };
          by[key].count += 1;
          by[key].total_ms += view.self;
          by[key].max_ms = Math.max(by[key].max_ms, view.self);
          return by;
        }, {}),
    )
      .sort((a, b) => b.total_ms - a.total_ms)
      .slice(0, 6)
      .map((view) => ({ ...view, total_ms: round(view.total_ms), max_ms: round(view.max_ms) })),
    frame_callbacks: of("callbacks")
      .filter((tick) => tick.at >= from && tick.at <= to)
      .reduce((sum, tick) => ({ signals: sum.signals + tick.signals, skips: sum.skips + tick.skips }), { signals: 0, skips: 0 }),
  };
}

// The rows are built either before a draw (a history page arriving) or inside one (the render that
// opens the channel): the useful frame is the first draw still running at the mark, and its present.
const usefulDraw = marks.first_history_rows === undefined ? undefined : draws.find((draw) => draw.at + draw.dur >= marks.first_history_rows);
const startup = {
  ...Object.fromEntries(Object.entries(marks).map(([name, at]) => [name, round(at)])),
  first_draw: round(draws[0]?.at),
  first_present: round(presents[0]?.at),
  first_useful_present: usefulDraw ? round(presents.find((present) => present.draw_at >= usefulDraw.at)?.at) : null,
  first_useful_draw_ms: usefulDraw ? round(usefulDraw.dur) : null,
};
const processStart = option("process-start-unix-ms");
if (processStart && origin) startup.exec_to_main = round(origin.unix_ms - Number(processStart));

const summary = { startup };
const injections = option("inputs") ? readLines(option("inputs")).filter((line) => line.t === "inject") : [];
const toProbeTime = (unixMs) => unixMs - origin.unix_ms;

const between = process.argv.indexOf("--between");
let from = Number(option("from") ?? 0);
let to = Number(option("to") ?? Infinity);
if (between > 0) {
  const start = injections.find((injection) => injection.name === process.argv[between + 1]);
  const end = injections.find((injection) => injection.name === process.argv[between + 2] && injection.unix_ms >= (start?.unix_ms ?? 0));
  if (!start || !end) throw new Error("--between: injection names not found");
  from = toProbeTime(start.unix_ms);
  to = toProbeTime(end.unix_ms) + 200;
}
if (!Number.isFinite(to)) to = Math.max(...events.filter((event) => typeof event.at === "number").map((event) => event.at));
summary.frames = frameStats(from, to);

// Each injection: its acting dispatch (a click acts on the button's release, which input.ps1 posts
// 30 ms after the press; a key on its press), the first frame presented after that dispatch, and
// the frames of the following 500 ms with the longest one (a surface's first opening, content
// arriving). Melli's 15 frames per second run underneath, so frame counts include them.
const RESULT_SPAN_MS = 500;
summary.inputs = injections
  .filter((injection) => (injection.kind ?? "input") === "input")
  .map((injection) => {
    const sentAt = toProbeTime(injection.unix_ms);
    const nextInjection = injections.find((other) => other.unix_ms > injection.unix_ms);
    const horizon = Math.min(sentAt + 3000, nextInjection ? toProbeTime(nextInjection.unix_ms) : Infinity);
    const dispatches = inputs.filter((input) => input.at >= sentAt - 1 && input.at <= Math.min(sentAt + 150, horizon) && input.inv);
    const dispatch = dispatches.find((input) => input.kind === "mouse_up") ?? dispatches[0];
    // Without an input dispatch (a window shown again), the first frame after the injection.
    const startsAt = dispatch ? dispatch.at : sentAt;
    const first = presents.find((present) => present.draw_at >= startsAt && present.at <= horizon);
    const following = first ? draws.filter((draw) => draw.at >= startsAt && draw.at <= Math.min(first.at + RESULT_SPAN_MS, horizon)) : [];
    return {
      name: injection.name,
      at: round(sentAt, 1),
      dispatch_kind: dispatch?.kind ?? null,
      dispatch_ms: dispatch ? round(dispatch.dur) : null,
      // Includes input.ps1's 30 ms between press and release for clicks.
      post_to_dispatch_ms: dispatch ? round(dispatch.at - sentAt) : null,
      dispatch_to_first_present_ms: first && dispatch ? round(first.at - dispatch.at) : null,
      post_to_first_present_ms: first ? round(first.at - sentAt) : null,
      frames_in_500_ms: following.length,
      longest_draw_in_500_ms: following.length ? round(Math.max(...following.map((draw) => draw.dur))) : null,
    };
  });
summary.lost_entries = of("lost").reduce((sum, lost) => sum + lost.n, 0);
process.stdout.write(`${JSON.stringify(summary, null, 1)}\n`);
