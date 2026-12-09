// Prints sample.ps1's JSON lines (scenario-memory.ps1's samples.jsonl) as a Markdown table.
//   node samples-table.mjs <samples.jsonl>
import { readFileSync } from "node:fs";

const samples = readFileSync(process.argv[2], "utf8")
  .split(/\r?\n/)
  .filter((line) => line.trim())
  .map((line) => JSON.parse(line.replace(/^﻿/, "")));
const main = (sample) => sample.busiest_threads.find((thread) => thread.name === "main") ?? { wakeups_per_s: 0, cpu_ms: 0 };
const vsync = (sample) => sample.busiest_threads.find((thread) => thread.name === "VSyncProvider") ?? { wakeups_per_s: 0 };
console.log("| Label | CPU % of a core | Wake-ups/s (main, vsync) | Working set MiB | Private bytes MiB | Private WS MiB | Threads |");
console.log("|---|---|---|---|---|---|---|");
for (const sample of samples) {
  console.log(
    `| ${sample.label} | ${sample.cpu_percent_of_one_core} | ${sample.wakeups_per_s} (${main(sample).wakeups_per_s}, ${vsync(sample).wakeups_per_s}) | ${sample.working_set_mib} | ${sample.private_bytes_mib} | ${sample.private_working_set_mib} | ${sample.threads} |`,
  );
}
