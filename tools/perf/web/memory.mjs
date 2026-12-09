// Memory of the signed-in shell (desktop, CPU ×1), each sample after three forced collections
// (HeapProfiler.collectGarbage): JS heap used, DOM nodes in the document, all live DOM nodes
// (Memory.getDOMCounters, so detached nodes show as the difference), listeners.
// Samples: after load; after visiting 10 channels and coming back; after --idle-minutes at rest;
// then every 5 minutes during --busy-minutes while another account posts a message every 10 s in
// the open live channel (the open channel keeps every message, so growth per message is the figure).
//
//   node tools/perf/web/memory.mjs [--idle-minutes=5] [--busy-minutes=30]
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { argument, collectGarbage, emulate, evaluate, launch, openChannel, openSignedIn, ORIGIN, OUT, readSeed, sleep, VISITED_CHANNELS } from "./lib.mjs";

const IDLE_MINUTES = Number(argument("idle-minutes", 5));
const BUSY_MINUTES = Number(argument("busy-minutes", 30));
const POST_INTERVAL_MILLISECONDS = 10000;
const SAMPLE_INTERVAL_MINUTES = 5;
const seed = readSeed();
const [ana, , cleo] = seed.users;

async function sample(session, label, extra = {}) {
  await collectGarbage(session);
  const { usedSize, totalSize } = await session.send("Runtime.getHeapUsage");
  const counters = await session.send("Memory.getDOMCounters");
  const row = {
    label,
    heapUsedMiB: +(usedSize / 1048576).toFixed(2),
    heapTotalMiB: +(totalSize / 1048576).toFixed(2),
    documentNodes: await evaluate(session, "document.getElementsByTagName('*').length"),
    attachedNodes: await evaluate(session, "(() => { const walker = document.createTreeWalker(document, NodeFilter.SHOW_ALL); let count = 1; while (walker.nextNode()) count++; return count; })()"),
    liveNodes: counters.nodes,
    listeners: counters.jsEventListeners,
    messagesShown: await evaluate(session, "document.querySelectorAll('[data-row-key]').length"),
    ...extra,
  };
  console.log(JSON.stringify(row));
  return row;
}

const session = await launch();
const samples = [];
try {
  await emulate(session, "desktop");
  await openSignedIn(session, ana.token);
  await sleep(3000);
  samples.push(await sample(session, "loaded"));

  for (const name of VISITED_CHANNELS) await openChannel(session, name, "desktop");
  await openChannel(session, "general", "desktop");
  await sleep(2000);
  samples.push(await sample(session, "after 10 channels"));

  // The traffic goes to the live channel, so "general" keeps its size for the other scripts.
  await openChannel(session, seed.liveChannelName, "desktop");
  await sleep(2000);

  await sleep(IDLE_MINUTES * 60000);
  samples.push(await sample(session, `after ${IDLE_MINUTES} min at rest`));

  const busyStarted = Date.now();
  let posted = 0;
  let nextSample = SAMPLE_INTERVAL_MINUTES;
  while (Date.now() - busyStarted < BUSY_MINUTES * 60000) {
    const response = await fetch(`${ORIGIN}/api/v1/channels/${seed.liveChannelId}/messages`, {
      method: "POST",
      headers: { "content-type": "application/json", authorization: `Bearer ${cleo.token}` },
      body: JSON.stringify({ content: `Message de fond numéro ${posted + 1}, pour la mesure de mémoire 🧪`, reply_to_id: null, nonce: null }),
    });
    if (response.ok) posted++;
    else console.log(`post failed: ${response.status}`);
    await sleep(POST_INTERVAL_MILLISECONDS);
    if ((Date.now() - busyStarted) / 60000 >= nextSample) {
      samples.push(await sample(session, `busy ${nextSample} min`, { posted }));
      nextSample += SAMPLE_INTERVAL_MINUTES;
    }
  }
  samples.push(await sample(session, `after ${BUSY_MINUTES} min busy`, { posted }));
} finally {
  await session.close();
}

const first = samples.find((row) => row.label === `after ${IDLE_MINUTES} min at rest`);
const last = samples.at(-1);
const lines = ["| sample | heap used MiB | elements | live nodes − attached nodes (detached) | listeners | messages shown | posted |", "|---|---|---|---|---|---|---|"];
for (const row of samples) lines.push(`| ${row.label} | ${row.heapUsedMiB} | ${row.documentNodes} | ${row.liveNodes} − ${row.attachedNodes} (${row.liveNodes - row.attachedNodes}) | ${row.listeners} | ${row.messagesShown} | ${row.posted ?? ""} |`);
if (first && last?.posted) {
  lines.push("", `Busy phase: ${last.posted} messages received; heap +${((last.heapUsedMiB - first.heapUsedMiB) * 1024).toFixed(0)} KiB (${(((last.heapUsedMiB - first.heapUsedMiB) * 1048576) / last.posted / 1024).toFixed(1)} KiB per message), elements +${last.documentNodes - first.documentNodes} (${((last.documentNodes - first.documentNodes) / last.posted).toFixed(1)} per message), detached nodes ${first.liveNodes - first.attachedNodes} → ${last.liveNodes - last.attachedNodes}.`);
}
const report = lines.join("\n");
console.log(`\n${report}`);
writeFileSync(join(OUT, "memory.md"), report);
writeFileSync(join(OUT, "memory.json"), JSON.stringify(samples, null, 2));
