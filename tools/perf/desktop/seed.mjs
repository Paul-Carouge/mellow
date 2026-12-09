// Seeds a local test instance for the desktop measurements, through the REST API only.
//   node seed.mjs [--base http://127.0.0.1:8080] [--big 1500]
// Creates (or reuses) four accounts, the "Perf Atelier" guild with 20 text channels besides
// "general", fills `perf-big` with --big varied messages and four pictures, and every other channel
// with 15 messages. Resumable: progress lives in %LOCALAPPDATA%\mellow-perf\seed.json (outside the
// repository: it holds session tokens of throwaway local accounts). Loopback instances only.
// The server's limits shape the pace: 10 messages per user and 30 per channel per 10 s, 600 per
// user per hour, so 1 500 messages take about 9 minutes with four authors.
import { mkdirSync, readFileSync, writeFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { deflateSync } from "node:zlib";

const argument = (name, fallback) => {
  const index = process.argv.indexOf(`--${name}`);
  return index > 0 ? process.argv[index + 1] : fallback;
};
const base = new URL(argument("base", "http://127.0.0.1:8080"));
if (!["127.0.0.1", "localhost", "[::1]"].includes(base.hostname)) {
  throw new Error(`refused: ${base} is not a loopback instance`);
}
const bigCount = Number(argument("big", "1500"));
const stateFolder = join(process.env.LOCALAPPDATA ?? ".", "mellow-perf");
const statePath = join(stateFolder, "seed.json");
mkdirSync(stateFolder, { recursive: true });
const state = existsSync(statePath) ? JSON.parse(readFileSync(statePath, "utf8")) : { accounts: {}, sent: {} };
const save = () => writeFileSync(statePath, JSON.stringify(state, null, 1));

export const PASSWORD = "mellow-perf-password-1";
export const ACCOUNTS = ["perf-viewer", "perf-author-b", "perf-author-c", "perf-author-d", "perf-ticker"];
const OTHER_CHANNEL_COUNT = 19;
const MESSAGES_PER_OTHER_CHANNEL = 15;
const BIG_CHANNEL = "perf-big";
const PICTURE_POSITIONS = new Set([bigCount - 40, bigCount - 25, bigCount - 12, bigCount - 3]);

const sleep = (milliseconds) => new Promise((resolve) => setTimeout(resolve, milliseconds));

async function call(method, path, { token, json, body, headers = {} } = {}) {
  for (;;) {
    const response = await fetch(new URL(`/api/v1/${path}`, base), {
      method,
      headers: {
        ...(token ? { Authorization: `Bearer ${token}` } : {}),
        ...(json !== undefined ? { "Content-Type": "application/json" } : {}),
        ...headers,
      },
      body: json !== undefined ? JSON.stringify(json) : body,
    });
    if (response.status === 429) {
      const wait = Number(response.headers.get("retry-after") ?? "2");
      await sleep(Math.max(1, wait) * 1000);
      continue;
    }
    const text = await response.text();
    if (!response.ok) {
      const error = new Error(`${method} ${path}: ${response.status} ${text.slice(0, 200)}`);
      error.status = response.status;
      throw error;
    }
    return text ? JSON.parse(text) : undefined;
  }
}

async function account(name) {
  if (state.accounts[name]) return state.accounts[name];
  let session;
  try {
    session = await call("POST", "auth/register", {
      json: { username: name, display_name: name, email: `${name}@perf.invalid`, password: PASSWORD, device_name: "perf seed" },
    });
  } catch (error) {
    if (error.status !== 409 && error.status !== 400) throw error;
    session = await call("POST", "auth/login", { json: { login: name, password: PASSWORD, device_name: "perf seed" } });
  }
  state.accounts[name] = { token: session.token, id: session.user.id };
  save();
  return state.accounts[name];
}

// A small PNG without dependencies: a colour gradient, so pictures decode and draw like photos.
function png(width, height, seed) {
  const crcTable = Array.from({ length: 256 }, (_, n) => {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    return c >>> 0;
  });
  const crc = (bytes) => {
    let c = 0xffffffff;
    for (const byte of bytes) c = crcTable[(c ^ byte) & 0xff] ^ (c >>> 8);
    return (c ^ 0xffffffff) >>> 0;
  };
  const chunk = (type, data) => {
    const out = Buffer.alloc(12 + data.length);
    out.writeUInt32BE(data.length, 0);
    out.write(type, 4, "ascii");
    data.copy(out, 8);
    out.writeUInt32BE(crc(out.subarray(4, 8 + data.length)), 8 + data.length);
    return out;
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 2, 0, 0, 0], 8);
  const rows = Buffer.alloc((width * 3 + 1) * height);
  for (let y = 0; y < height; y++) {
    const row = y * (width * 3 + 1);
    for (let x = 0; x < width; x++) {
      const at = row + 1 + x * 3;
      rows[at] = (x * 255) / width + seed * 40;
      rows[at + 1] = (y * 255) / height;
      rows[at + 2] = ((x + y + seed * 97) * 3) % 256;
    }
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(rows)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

const SAMPLES = [
  (i) => `Message ${i}: a short line.`,
  (i) => `**Bold**, *italic*, \`code\` and a link https://example.org/page/${i} in message ${i}.`,
  (i) => `> A quote that spans\n> two lines (${i})\n\nand the answer after it.`,
  (i) => `A list:\n- first item ${i}\n- second item with **bold**\n- third item`,
  (i) => "```rust\nfn main() {\n    let total: u64 = (1..=" + i + ").sum();\n    println!(\"{total}\");\n}\n```",
  (i) => `Emoji 🎉🔥✨ and text ${i} 😄 👍`,
  (i) => `${"A longer paragraph that wraps over several lines in a normal window, the kind people write when they explain something. ".repeat(3)}(${i})`,
  (i) => `||a spoiler ${i}|| then plain text`,
  (i) => `# Heading ${i}\nSome text under a heading.`,
  (i) => `1. one\n2. two\n3. three (${i})`,
];

async function send(token, channelId, content, extra = {}) {
  return call("POST", `channels/${channelId}/messages`, { token, json: { content, ...extra } });
}

async function main() {
  const health = await fetch(new URL("/api/v1/health", base)).catch(() => null);
  if (!health?.ok) throw new Error(`no instance at ${base}`);
  const authors = [];
  for (const name of ACCOUNTS) authors.push(await account(name));
  const viewer = authors[0];

  if (!state.guild) {
    const guild = await call("POST", "guilds", { token: viewer.token, json: { name: "Perf Atelier" } });
    state.guild = { id: guild.id, channels: {} };
    for (const channel of guild.channels) if (channel.kind === "text") state.guild.channels[channel.name] = channel.id;
    save();
  }
  const guildId = state.guild.id;
  const wanted = [BIG_CHANNEL, ...Array.from({ length: OTHER_CHANNEL_COUNT }, (_, i) => `salon-${String(i + 1).padStart(2, "0")}`)];
  for (const name of wanted) {
    if (state.guild.channels[name]) continue;
    const channel = await call("POST", `guilds/${guildId}/channels`, { token: viewer.token, json: { kind: "text", name, topic: "" } });
    state.guild.channels[name] = channel.id;
    save();
  }
  if (!state.joined) {
    const invite = await call("POST", `guilds/${guildId}/invites`, { token: viewer.token, json: { max_uses: null, expires_in_seconds: null } });
    for (const author of authors.slice(1)) {
      try {
        await call("POST", `invites/${invite.code}`, { token: author.token });
      } catch (error) {
        if (error.status !== 409) throw error;
      }
    }
    state.joined = true;
    save();
  }

  // Four authors in turn, one message every 350 ms: under 30 per channel and 10 per user per 10 s.
  const fill = async (name, count, withPictures) => {
    const channelId = state.guild.channels[name];
    for (let i = state.sent[name] ?? 0; i < count; i++) {
      const author = authors[i % 4];
      const started = Date.now();
      if (withPictures && PICTURE_POSITIONS.has(i)) {
        const picture = await call("POST", `channels/${channelId}/attachments`, {
          token: author.token,
          body: png(1200, 800, i % 7),
          headers: { "Content-Type": "image/png", "X-Mellow-File-Name": encodeURIComponent(`picture-${i}.png`) },
        });
        await send(author.token, channelId, `A picture (${i})`, { attachment_ids: [picture.id] });
      } else {
        await send(author.token, channelId, SAMPLES[i % SAMPLES.length](i));
      }
      state.sent[name] = i + 1;
      if (i % 25 === 0) {
        save();
        process.stdout.write(`${name}: ${i + 1}/${count}\n`);
      }
      await sleep(Math.max(0, 350 - (Date.now() - started)));
    }
    save();
  };
  for (const name of wanted.slice(1)) await fill(name, MESSAGES_PER_OTHER_CHANNEL, false);
  await fill(BIG_CHANNEL, bigCount, true);
  process.stdout.write(`seeded: guild ${guildId}, ${BIG_CHANNEL} ${state.guild.channels[BIG_CHANNEL]}\n`);
}

await main();
