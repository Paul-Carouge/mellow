// What the web client ships and runs at startup:
//  1. every file of web/dist/assets: raw, gzip and brotli bytes (the precompressed siblings);
//  2. the first-render set named by index.html (entry, modulepreload, stylesheet, preloaded font);
//  3. a live start of the signed-in shell (desktop CPU ×1 and phone CPU ×4, 5 runs each): files
//     fetched until ready, JS and CSS coverage (bytes used / loaded per file), main-thread script,
//     style and layout time from Performance.getMetrics;
//  4. with --attribute: a sourcemapped build into a temporary folder, bytes of the largest chunks
//     attributed to their source modules (node_modules grouped by package).
//
//   node tools/perf/web/bundle.mjs [--runs=5] [--attribute]
import { existsSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { pathToFileURL } from "node:url";
import { brotliCompressSync, gzipSync } from "node:zlib";
import { argument, emulate, evaluate, HERE, launch, median, ORIGIN, OUT, readSeed, setSessionCookie, sleep, SHELL_READY, summary, waitFor } from "./lib.mjs";

const WEB = join(HERE, "..", "..", "..", "web");
const DIST = join(WEB, "dist");
const RUNS = Number(argument("runs", 5));
const kib = (bytes) => (bytes / 1024).toFixed(1);

// 1. Static sizes.
function sizesOf(directory) {
  const rows = [];
  for (const name of readdirSync(directory)) {
    const path = join(directory, name);
    if (statSync(path).isDirectory() || /\.(br|gz)$/.test(name)) continue;
    const raw = readFileSync(path);
    const sibling = (suffix, compress) => (existsSync(path + suffix) ? statSync(path + suffix).size : compress(raw).length);
    rows.push({ name, raw: raw.length, gzip: sibling(".gz", gzipSync), brotli: sibling(".br", brotliCompressSync) });
  }
  return rows.sort((a, b) => b.raw - a.raw);
}
const assets = sizesOf(join(DIST, "assets"));
const byType = {};
for (const row of assets) {
  const type = row.name.split(".").at(-1);
  byType[type] ??= { files: 0, raw: 0, gzip: 0, brotli: 0 };
  byType[type].files++;
  byType[type].raw += row.raw;
  byType[type].gzip += row.gzip;
  byType[type].brotli += row.brotli;
}

// 2. First-render set from index.html.
const html = readFileSync(join(DIST, "index.html"), "utf8");
const firstRender = [...html.matchAll(/(?:src|href)="\/assets\/([^"]+)"/g)].map((match) => match[1]);
const firstRenderRows = assets.filter((row) => firstRender.includes(row.name));
const total = (rows, key) => rows.reduce((sum, row) => sum + row[key], 0);

// 3. Live start.
function usedBytesFromBlockCoverage(functions, length) {
  const counts = new Uint8Array(length);
  const ranges = functions.flatMap((entry) => entry.ranges).sort((a, b) => b.endOffset - b.startOffset - (a.endOffset - a.startOffset));
  for (const range of ranges) counts.fill(range.count > 0 ? 1 : 0, range.startOffset, Math.min(range.endOffset, length));
  let used = 0;
  for (const value of counts) used += value;
  return used;
}

async function liveStart(deviceName) {
  const session = await launch();
  try {
    const seed = readSeed();
    await emulate(session, deviceName);
    await setSessionCookie(session, seed.users[0].token);
    await session.send("Network.setCacheDisabled", { cacheDisabled: true });
    await session.send("Profiler.enable");
    await session.send("Debugger.enable");
    await session.send("Profiler.startPreciseCoverage", { callCount: false, detailed: true });
    await session.send("DOM.enable");
    await session.send("CSS.enable");
    const styleSheetLengths = new Map();
    session.on((frame) => {
      if (frame.method === "CSS.styleSheetAdded") styleSheetLengths.set(frame.params.header.styleSheetId, { url: frame.params.header.sourceURL, length: frame.params.header.length });
    });
    await session.send("CSS.startRuleUsageTracking");
    const requests = new Map();
    session.on((frame) => {
      if (frame.method === "Network.responseReceived") requests.set(frame.params.requestId, { url: frame.params.response.url, type: frame.params.type, encoded: 0 });
      if (frame.method === "Network.loadingFinished" && requests.has(frame.params.requestId)) requests.get(frame.params.requestId).encoded = frame.params.encodedDataLength;
    });
    await session.send("Performance.enable");
    await session.send("Page.enable");
    const navigationStarted = Date.now();
    await session.send("Page.navigate", { url: `${ORIGIN}/` });
    await waitFor(session, SHELL_READY, { timeoutMilliseconds: 60000, intervalMilliseconds: 20 });
    const readyAfterMs = Date.now() - navigationStarted;
    await sleep(1500);
    const { metrics } = await session.send("Performance.getMetrics");
    const metric = (name) => metrics.find((entry) => entry.name === name)?.value ?? NaN;
    const { result: coverage } = await session.send("Profiler.takePreciseCoverage");
    const { ruleUsage } = await session.send("CSS.stopRuleUsageTracking");
    const scripts = [];
    for (const entry of coverage) {
      if (!entry.url.startsWith(ORIGIN)) continue;
      const { scriptSource } = await session.send("Debugger.getScriptSource", { scriptId: entry.scriptId }).catch(() => ({ scriptSource: null }));
      if (scriptSource === null) continue;
      scripts.push({ file: entry.url.replace(`${ORIGIN}/assets/`, ""), length: scriptSource.length, used: usedBytesFromBlockCoverage(entry.functions, scriptSource.length) });
    }
    // Rules can be reported more than once (nested at-rules): count each used byte once.
    const usedMasks = new Map();
    for (const rule of ruleUsage) {
      const sheet = styleSheetLengths.get(rule.styleSheetId);
      if (!rule.used || !sheet) continue;
      if (!usedMasks.has(rule.styleSheetId)) usedMasks.set(rule.styleSheetId, new Uint8Array(sheet.length));
      usedMasks.get(rule.styleSheetId).fill(1, rule.startOffset, Math.min(rule.endOffset, sheet.length));
    }
    const cssUsed = new Map([...usedMasks].map(([id, mask]) => [id, mask.reduce((sum, value) => sum + value, 0)]));
    const styles = [...styleSheetLengths.entries()]
      .filter(([, sheet]) => sheet.url.startsWith(ORIGIN))
      .map(([id, sheet]) => ({ file: sheet.url.replace(`${ORIGIN}/assets/`, ""), length: sheet.length, used: cssUsed.get(id) ?? 0 }));
    const fetched = [...requests.values()].filter((request) => request.url.startsWith(ORIGIN));
    return {
      readyAfterMs,
      scriptMs: metric("ScriptDuration") * 1000,
      styleMs: metric("RecalcStyleDuration") * 1000,
      layoutMs: metric("LayoutDuration") * 1000,
      taskMs: metric("TaskDuration") * 1000,
      heapMiB: metric("JSHeapUsedSize") / 1048576,
      domNodes: await evaluate(session, "document.getElementsByTagName('*').length"),
      requests: fetched.length,
      assetFiles: fetched.filter((request) => request.url.includes("/assets/")).map((request) => request.url.replace(`${ORIGIN}/assets/`, "")),
      encodedBytes: fetched.reduce((sum, request) => sum + request.encoded, 0),
      scripts,
      styles,
    };
  } finally {
    await session.close();
  }
}

const live = {};
for (const deviceName of ["desktop", "mobile"]) {
  live[deviceName] = [];
  for (let run = 1; run <= RUNS; run++) {
    const result = await liveStart(deviceName);
    live[deviceName].push(result);
    console.log(deviceName, run, JSON.stringify({ readyAfterMs: result.readyAfterMs, scriptMs: Math.round(result.scriptMs), styleMs: Math.round(result.styleMs), layoutMs: Math.round(result.layoutMs), requests: result.requests }));
  }
}

// 4. Attribution of the largest chunks to source modules.
async function attribute() {
  // Relative to web/: the build's precompress plugin joins root and outDir, so an absolute
  // outDir breaks it. node_modules is ignored by git.
  const relativeOutDir = "node_modules/.perf-sourcemapped-dist";
  const outDir = join(WEB, relativeOutDir);
  try {
    const vite = await import(pathToFileURL(join(WEB, "node_modules", "vite", "dist", "node", "index.js")).href);
    // The project's config reads its own files relative to the working directory.
    const previousDirectory = process.cwd();
    process.chdir(WEB);
    await vite.build({ root: WEB, logLevel: "silent", build: { sourcemap: true, outDir: relativeOutDir, emptyOutDir: true } }).finally(() => process.chdir(previousDirectory));
    const maps = readdirSync(join(outDir, "assets")).filter((name) => name.endsWith(".js.map"));
    const chunks = [];
    for (const mapName of maps) {
      const map = JSON.parse(readFileSync(join(outDir, "assets", mapName), "utf8"));
      const code = readFileSync(join(outDir, "assets", mapName.replace(/\.map$/, "")), "utf8");
      chunks.push({ name: mapName.replace(/-[\w-]{8}\.js\.map$/, ""), length: code.length, modules: bytesPerSource(map, code) });
    }
    return chunks.sort((a, b) => b.length - a.length).slice(0, 8);
  } finally {
    rmSync(outDir, { recursive: true, force: true });
  }
}

const BASE64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/** Decodes the mappings and gives each generated byte to the source its segment names. */
function bytesPerSource(map, code) {
  const lines = code.split("\n");
  const owners = new Map();
  let source = 0;
  const groupName = (path) => {
    const packageMatch = /node_modules\/((?:@[^/]+\/)?[^/]+)/.exec(path);
    return packageMatch ? `npm:${packageMatch[1]}` : path.replace(/^(\.\.\/)+/, "");
  };
  map.mappings.split(";").forEach((lineMappings, lineIndex) => {
    const lineLength = (lines[lineIndex] ?? "").length + 1;
    let column = 0;
    const segments = [];
    for (const segment of lineMappings.split(",")) {
      if (!segment) continue;
      const values = [];
      let value = 0;
      let shift = 0;
      for (const character of segment) {
        const digit = BASE64.indexOf(character);
        value += (digit & 31) << shift;
        if (digit & 32) shift += 5;
        else {
          values.push(value & 1 ? -(value >> 1) : value >> 1);
          value = 0;
          shift = 0;
        }
      }
      column += values[0];
      if (values.length > 1) source += values[1];
      segments.push({ column, source: values.length > 1 ? source : -1 });
    }
    segments.forEach((segment, index) => {
      const end = segments[index + 1]?.column ?? lineLength;
      const name = segment.source >= 0 ? groupName(map.sources[segment.source]) : "(generated)";
      owners.set(name, (owners.get(name) ?? 0) + (end - segment.column));
    });
  });
  return [...owners.entries()].sort((a, b) => b[1] - a[1]).slice(0, 12);
}

const attribution = process.argv.includes("--attribute") ? await attribute() : null;

// Report.
const lines = [];
lines.push(`## Assets (web/dist/assets, ${assets.length} files)`);
lines.push("| type | files | raw KiB | gzip KiB | brotli KiB |", "|---|---|---|---|---|");
for (const [type, row] of Object.entries(byType).sort((a, b) => b[1].raw - a[1].raw)) lines.push(`| ${type} | ${row.files} | ${kib(row.raw)} | ${kib(row.gzip)} | ${kib(row.brotli)} |`);
lines.push("", "Largest JS/CSS files:", "| file | raw KiB | gzip KiB | brotli KiB | first render |", "|---|---|---|---|---|");
for (const row of assets.filter((entry) => /\.(js|css)$/.test(entry.name)).slice(0, 15)) lines.push(`| ${row.name} | ${kib(row.raw)} | ${kib(row.gzip)} | ${kib(row.brotli)} | ${firstRender.includes(row.name) ? "yes" : ""} |`);
lines.push("", `First-render set named by index.html: ${firstRenderRows.length} files, raw ${kib(total(firstRenderRows, "raw"))} KiB, gzip ${kib(total(firstRenderRows, "gzip"))} KiB, brotli ${kib(total(firstRenderRows, "brotli"))} KiB.`);
for (const [deviceName, runs] of Object.entries(live)) {
  lines.push("", `## Live start, ${deviceName} (CPU ×${deviceName === "mobile" ? 4 : 1}, no network throttling, ${RUNS} runs, median (min–max))`);
  lines.push(`- ready (newest message shown) after navigation: ${summary(runs.map((run) => run.readyAfterMs))} ms`);
  lines.push(`- main thread until ready + 1.5 s: script ${summary(runs.map((run) => run.scriptMs))} ms, style ${summary(runs.map((run) => run.styleMs))} ms, layout ${summary(runs.map((run) => run.layoutMs))} ms, all tasks ${summary(runs.map((run) => run.taskMs))} ms`);
  lines.push(`- requests to the instance: ${summary(runs.map((run) => run.requests))}, transferred ${summary(runs.map((run) => run.encodedBytes / 1024), 1)} KiB; heap ${summary(runs.map((run) => run.heapMiB), 1)} MiB; DOM nodes ${summary(runs.map((run) => run.domNodes))}`);
  const first = runs[0];
  lines.push(`- asset files fetched (${first.assetFiles.length}): ${first.assetFiles.join(", ")}`);
  lines.push("", "| script | loaded KiB | used KiB | used % |", "|---|---|---|---|");
  const scripts = first.scripts.sort((a, b) => b.length - a.length);
  for (const script of scripts) lines.push(`| ${script.file} | ${kib(script.length)} | ${kib(script.used)} | ${Math.round((100 * script.used) / script.length)} |`);
  lines.push(`| **all JS** | ${kib(total(scripts, "length"))} | ${kib(total(scripts, "used"))} | ${Math.round((100 * total(scripts, "used")) / total(scripts, "length"))} |`);
  for (const style of first.styles) lines.push(`| ${style.file} (CSS) | ${kib(style.length)} | ${kib(style.used)} | ${Math.round((100 * style.used) / Math.max(1, style.length))} |`);
}
if (attribution) {
  lines.push("", "## Largest chunks by source module (sourcemapped build)");
  for (const chunk of attribution) {
    lines.push("", `${chunk.name}: ${kib(chunk.length)} KiB`);
    for (const [module, bytes] of chunk.modules) lines.push(`- ${module}: ${kib(bytes)} KiB`);
  }
}
const report = lines.join("\n");
console.log(`\n${report}`);
writeFileSync(join(OUT, "bundle.md"), report);
writeFileSync(join(OUT, "bundle.json"), JSON.stringify({ assets, firstRender, live, attribution }, null, 2));
console.log(`\n(written to ${relative(process.cwd(), join(OUT, "bundle.md"))})`);
