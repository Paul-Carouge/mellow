// Bytes on the wire for the signed-in shell (desktop, CPU ×1, no network throttling):
//  - cold start (fresh profile) and warm start (reload with the HTTP cache): requests, bytes
//    received by kind (HTTP encodedDataLength, WebSocket frame payloads), Content-Encoding of
//    every response;
//  - a reconnection: the page's own gateway socket is closed (WebSocket kept by an init script),
//    bytes and requests until the client is back;
//  - per message received: 20 messages posted by another account through REST, one every 1.5 s,
//    in the open live channel.
// WebSocket frames are counted by payload length: the gateway negotiates no compression (checked
// in the handshake's Sec-WebSocket-Extensions), so that is what crosses the wire, plus 2–14 bytes
// of framing each.
//
//   node tools/perf/web/network.mjs [--runs=5]
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { argument, emulate, evaluate, launch, openChannel, ORIGIN, OUT, readSeed, setSessionCookie, sleep, SHELL_READY, summary, waitFor } from "./lib.mjs";

const RUNS = Number(argument("runs", 5));
const MESSAGES_RECEIVED = 20;
const seed = readSeed();
const [ana, , cleo] = seed.users;

const KEEP_SOCKETS = `(() => {
  const Original = window.WebSocket;
  window.__sockets = [];
  window.WebSocket = class extends Original { constructor(...args) { super(...args); window.__sockets.push(this); } };
})()`;

function recorder(session) {
  const state = { requests: new Map(), framesReceived: [], framesSent: [], extensions: null };
  session.on(({ method, params }) => {
    if (method === "Network.requestWillBeSent") state.requests.set(params.requestId, { url: params.request.url, method: params.request.method, type: params.type, bytes: 0, encoding: null, fromCache: false });
    if (method === "Network.responseReceived" && state.requests.has(params.requestId)) {
      const request = state.requests.get(params.requestId);
      const headers = Object.fromEntries(Object.entries(params.response.headers).map(([key, value]) => [key.toLowerCase(), value]));
      request.status = params.response.status;
      request.encoding = headers["content-encoding"] ?? null;
      request.contentType = headers["content-type"] ?? "";
      request.fromCache ||= params.response.fromDiskCache || params.response.fromMemoryCache || params.response.status === 304;
    }
    if (method === "Network.requestServedFromCache" && state.requests.has(params.requestId)) state.requests.get(params.requestId).fromCache = true;
    if (method === "Network.dataReceived" && state.requests.has(params.requestId)) state.requests.get(params.requestId).decoded = (state.requests.get(params.requestId).decoded ?? 0) + params.dataLength;
    if (method === "Network.loadingFinished" && state.requests.has(params.requestId)) state.requests.get(params.requestId).bytes = params.encodedDataLength;
    if (method === "Network.webSocketFrameReceived") state.framesReceived.push(params.response.payloadData.length);
    if (method === "Network.webSocketFrameSent") state.framesSent.push(params.response.payloadData.length);
    if (method === "Network.webSocketHandshakeResponseReceived") state.extensions = params.response.headers["Sec-WebSocket-Extensions"] ?? params.response.headers["sec-websocket-extensions"] ?? "none";
  });
  return {
    state,
    snapshot() {
      const requests = [...state.requests.values()];
      const httpBytes = requests.reduce((sum, request) => sum + request.bytes, 0);
      const byKind = {};
      for (const request of requests) {
        const kind = request.type ?? "Other";
        byKind[kind] ??= { requests: 0, bytes: 0 };
        byKind[kind].requests++;
        byKind[kind].bytes += request.bytes;
      }
      return {
        requests: requests.length,
        requestsFromCache: requests.filter((request) => request.fromCache).length,
        httpBytes,
        byKind,
        wsReceivedFrames: state.framesReceived.length,
        wsReceivedBytes: state.framesReceived.reduce((sum, value) => sum + value, 0),
        wsSentFrames: state.framesSent.length,
        wsSentBytes: state.framesSent.reduce((sum, value) => sum + value, 0),
        list: requests,
      };
    },
    reset() {
      state.requests.clear();
      state.framesReceived.length = 0;
      state.framesSent.length = 0;
    },
  };
}

async function settle(session) {
  await waitFor(session, SHELL_READY, { timeoutMilliseconds: 60000 });
  await sleep(3000);
}

async function measure() {
  const session = await launch();
  try {
    await emulate(session, "desktop");
    await setSessionCookie(session, ana.token);
    await session.send("Page.enable");
    await session.send("Page.addScriptToEvaluateOnNewDocument", { source: KEEP_SOCKETS });
    const network = recorder(session);
    await session.send("Page.navigate", { url: `${ORIGIN}/` });
    await settle(session);
    const cold = network.snapshot();

    network.reset();
    await session.send("Page.reload");
    await settle(session);
    const warm = network.snapshot();

    network.reset();
    await evaluate(session, "window.__sockets.at(-1).close(); true");
    await waitFor(session, "window.__sockets.length >= 2 && window.__sockets.at(-1).readyState === 1", { timeoutMilliseconds: 60000 });
    await sleep(3000);
    const reconnection = network.snapshot();

    // The traffic goes to the live channel, so "general" keeps its size for the other scripts.
    await openChannel(session, seed.liveChannelName, "desktop");
    await sleep(2000);
    network.reset();
    for (let index = 0; index < MESSAGES_RECEIVED; index++) {
      const response = await fetch(`${ORIGIN}/api/v1/channels/${seed.liveChannelId}/messages`, {
        method: "POST",
        headers: { "content-type": "application/json", authorization: `Bearer ${cleo.token}` },
        body: JSON.stringify({ content: `Message reçu pour la mesure réseau, numéro ${index + 1} 📨`, reply_to_id: null, nonce: null }),
      });
      if (!response.ok) throw new Error(`send ${response.status} ${await response.text()}`);
      await sleep(1500);
    }
    await sleep(2000);
    const received = network.snapshot();
    return { cold, warm, reconnection, received, extensions: network.state.extensions };
  } finally {
    await session.close();
  }
}

const runs = [];
for (let run = 1; run <= RUNS; run++) {
  const result = await measure();
  runs.push(result);
  const brief = (snapshot) => ({ requests: snapshot.requests, cached: snapshot.requestsFromCache, httpKiB: +(snapshot.httpBytes / 1024).toFixed(1), wsInKiB: +(snapshot.wsReceivedBytes / 1024).toFixed(1), wsOutKiB: +(snapshot.wsSentBytes / 1024).toFixed(1) });
  console.log(run, JSON.stringify({ cold: brief(result.cold), warm: brief(result.warm), reconnection: brief(result.reconnection), received: brief(result.received) }));
}

const kib = (values) => summary(values.map((value) => value / 1024), 1);
const lines = [`Gateway WebSocket extensions: ${runs[0].extensions}`, "", "| phase | requests | from cache | HTTP KiB | WS in KiB (frames) | WS out KiB (frames) |", "|---|---|---|---|---|---|"];
for (const phase of ["cold", "warm", "reconnection", "received"]) {
  const pick = (key) => runs.map((run) => run[phase][key]);
  lines.push(`| ${phase} | ${summary(pick("requests"))} | ${summary(pick("requestsFromCache"))} | ${kib(pick("httpBytes"))} | ${kib(pick("wsReceivedBytes"))} (${summary(pick("wsReceivedFrames"))}) | ${kib(pick("wsSentBytes"))} (${summary(pick("wsSentFrames"))}) |`);
}
const perMessage = runs.map((run) => (run.received.wsReceivedBytes + run.received.httpBytes) / MESSAGES_RECEIVED);
lines.push("", `Per message received: ${summary(perMessage)} bytes (WS + HTTP), HTTP requests per message ${summary(runs.map((run) => run.received.requests / MESSAGES_RECEIVED), 2)}, WS frames per message ${summary(runs.map((run) => run.received.wsReceivedFrames / MESSAGES_RECEIVED), 2)}`);
lines.push("", "Cold start by kind (first run):", "| kind | requests | KiB on the wire |", "|---|---|---|");
for (const [kind, row] of Object.entries(runs[0].cold.byKind)) lines.push(`| ${kind} | ${row.requests} | ${(row.bytes / 1024).toFixed(1)} |`);
lines.push("", "Cold start responses (first run): status, Content-Encoding, wire / decoded bytes:", "| request | type | status | encoding | wire B | decoded B |", "|---|---|---|---|---|---|");
for (const request of runs[0].cold.list) lines.push(`| ${request.method} ${request.url.replace(ORIGIN, "")} | ${request.type} | ${request.status ?? ""} | ${request.encoding ?? "none"} | ${request.bytes} | ${request.decoded ?? ""} |`);
lines.push("", "Requests during the 20 received messages (first run):");
for (const request of runs[0].received.list) lines.push(`- ${request.method} ${request.url.replace(ORIGIN, "")} ${request.status ?? ""} ${request.bytes} B`);
lines.push("", "Requests during the reconnection (first run):");
for (const request of runs[0].reconnection.list) lines.push(`- ${request.method} ${request.url.replace(ORIGIN, "")} ${request.status ?? ""} ${request.bytes} B`);
const report = lines.join("\n");
console.log(`\n${RUNS} runs, median (min–max):\n${report}`);
writeFileSync(join(OUT, "network.md"), report);
writeFileSync(join(OUT, "network.json"), JSON.stringify(runs.map((run) => ({ ...run, cold: { ...run.cold, list: undefined } })), null, 2));
