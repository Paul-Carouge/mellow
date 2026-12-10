// Lighthouse 12.8.2 on the signed-in shell (general channel open) and on the sign-in page, mobile
// and desktop, N runs each in a fresh browser profile (cold cache), median and range.
// Devtools throttling by default: the simulated one does not model the WebSocket, so its shell LCP
// swings by a second between runs (docs/development-notes.md, "Testing the phone web client").
//
//   node tools/perf/web/lighthouse.mjs [--runs=3] [--throttling=devtools|simulate] [--only=mobile-shell,...]
import { execSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { argument, launch, median, ORIGIN, OUT, readSeed, setSessionCookie, summary } from "./lib.mjs";

const RUNS = Number(argument("runs", 3));
const THROTTLING = argument("throttling", "devtools");
const ONLY = argument("only", "")?.split(",").filter(Boolean);
const LIGHTHOUSE = "lighthouse@12.8.2";
const seed = readSeed();
const ana = seed.users[0];
const folder = join(OUT, "lighthouse");
mkdirSync(folder, { recursive: true });

const CASES = [
  { name: "mobile-shell", formFactor: "mobile", signedIn: true },
  { name: "mobile-signin", formFactor: "mobile", signedIn: false },
  { name: "desktop-shell", formFactor: "desktop", signedIn: true },
  { name: "desktop-signin", formFactor: "desktop", signedIn: false },
].filter((entry) => ONLY.length === 0 || ONLY.includes(entry.name));

function metricsOf(report) {
  const audit = (key) => report.audits[key]?.numericValue;
  return {
    performance: Math.round(report.categories.performance.score * 100),
    FCP: audit("first-contentful-paint"),
    LCP: audit("largest-contentful-paint"),
    TBT: audit("total-blocking-time"),
    CLS: audit("cumulative-layout-shift"),
    SI: audit("speed-index"),
    TTI: audit("interactive"),
    bytesKiB: audit("total-byte-weight") / 1024,
    requests: report.audits["network-requests"]?.details?.items?.length,
    mainThreadMs: audit("mainthread-work-breakdown"),
    bootupMs: audit("bootup-time"),
    lcpElement: report.audits["largest-contentful-paint-element"]?.details?.items?.[0]?.items?.[0]?.node?.snippet?.slice(0, 80),
  };
}

const results = {};
for (const testCase of CASES) {
  results[testCase.name] = [];
  for (let run = 1; run <= RUNS; run++) {
    const session = await launch();
    try {
      if (testCase.signedIn) await setSessionCookie(session, ana.token);
      const outputPath = join(folder, `${testCase.name}-${THROTTLING}-${run}.json`);
      // One command string: every part is a constant or a number, nothing from outside.
      execSync(
        [
          "npx",
          "-y",
          LIGHTHOUSE,
          `${ORIGIN}/`,
          `--port=${session.port}`,
          "--quiet",
          "--disable-storage-reset",
          `--throttling-method=${THROTTLING}`,
          ...(testCase.formFactor === "desktop" ? ["--preset=desktop"] : []),
          "--only-categories=performance",
          "--output=json",
          `--output-path="${outputPath}"`,
        ].join(" "),
        { stdio: "ignore" },
      );
      const metrics = metricsOf(JSON.parse(readFileSync(outputPath, "utf8")));
      results[testCase.name].push(metrics);
      console.log(testCase.name, run, JSON.stringify({ ...metrics, lcpElement: undefined }));
    } finally {
      await session.close();
    }
  }
}

const table = ["| case | perf | FCP ms | LCP ms | TBT ms | CLS | SI ms | KiB | requests | LCP element |", "|---|---|---|---|---|---|---|---|---|---|"];
for (const [name, runs] of Object.entries(results)) {
  const column = (key, digits = 0) => summary(runs.map((run) => run[key]), digits);
  table.push(
    `| ${name} | ${column("performance")} | ${column("FCP")} | ${column("LCP")} | ${column("TBT")} | ${column("CLS", 3)} | ${column("SI")} | ${column("bytesKiB")} | ${median(runs.map((run) => run.requests))} | \`${runs[0]?.lcpElement ?? ""}\` |`,
  );
}
console.log(`\nLighthouse ${LIGHTHOUSE}, ${THROTTLING} throttling, ${RUNS} runs, median (min–max):\n${table.join("\n")}`);
writeFileSync(join(OUT, `lighthouse-${THROTTLING}.json`), JSON.stringify(results, null, 2));
