// Live traffic for the long memory run: `perf-ticker` posts one message every --every seconds to
// --channel (a channel name from seed.json) for --minutes.
//   node ticker.mjs [--channel perf-big] [--every 10] [--minutes 30]
import { readFileSync } from "node:fs";
import { join } from "node:path";

const argument = (name, fallback) => {
  const index = process.argv.indexOf(`--${name}`);
  return index > 0 ? process.argv[index + 1] : fallback;
};
const base = new URL(argument("base", "http://127.0.0.1:8080"));
if (!["127.0.0.1", "localhost", "[::1]"].includes(base.hostname)) throw new Error(`refused: ${base} is not loopback`);
const state = JSON.parse(readFileSync(join(process.env.LOCALAPPDATA ?? ".", "mellow-perf", "seed.json"), "utf8"));
const channelId = state.guild.channels[argument("channel", "perf-big")];
const token = state.accounts["perf-ticker"].token;
const everyMilliseconds = Number(argument("every", "10")) * 1000;
const end = Date.now() + Number(argument("minutes", "30")) * 60_000;

let sent = 0;
while (Date.now() < end) {
  const response = await fetch(new URL(`/api/v1/channels/${channelId}/messages`, base), {
    method: "POST",
    headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
    body: JSON.stringify({ content: `Tick ${++sent} at ${new Date().toISOString()}` }),
  });
  if (!response.ok) process.stderr.write(`tick ${sent}: ${response.status}\n`);
  await new Promise((resolve) => setTimeout(resolve, everyMilliseconds));
}
process.stdout.write(`${sent} messages sent\n`);
