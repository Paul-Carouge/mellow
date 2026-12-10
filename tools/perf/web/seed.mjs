// Seeds a local instance for the web client's performance measurements, through the REST API only:
// three accounts, one server with 6 categories (24 text and 2 voice channels), a "general" channel
// with 520 varied messages (Markdown, code, quotes, links, emoji, replies, 4 pictures, 2 files),
// 15 messages in each of 11 other channels, 5 in the live channel "evenements" (the traffic of the
// network and memory scripts goes there), and two direct conversations. Respects the rate limits
// (429 → waits Retry-After). Writes the tokens and ids to .seed.json (gitignored).
//
//   ORIGIN=http://127.0.0.1:18082 node tools/perf/web/seed.mjs
import { writeFileSync } from "node:fs";
import { deflateSync, crc32 } from "node:zlib";
import { ORIGIN, SEED_FILE, sleep } from "./lib.mjs";

const API = `${ORIGIN}/api/v1`;
const PASSWORD = "perf-test-password-1";
const BIG_CHANNEL_MESSAGES = Number(process.env.BIG_CHANNEL_MESSAGES ?? 520);
const OTHER_CHANNEL_MESSAGES = 15;
const OTHER_CHANNELS_WITH_MESSAGES = 11;
const LIVE_CHANNEL_NAME = "evenements";

async function call(token, method, path, body, extraHeaders = {}) {
  for (;;) {
    const isRaw = body instanceof Uint8Array;
    const response = await fetch(API + path, {
      method,
      headers: {
        ...(isRaw ? { "content-type": "application/octet-stream" } : { "content-type": "application/json" }),
        ...(token ? { authorization: `Bearer ${token}` } : {}),
        ...extraHeaders,
      },
      body: body === undefined ? undefined : isRaw ? body : JSON.stringify(body),
    });
    if (response.status === 429) {
      await sleep(Number(response.headers.get("retry-after") ?? 2) * 1000 + 250);
      continue;
    }
    const text = await response.text();
    if (!response.ok) throw new Error(`${method} ${path} → ${response.status} ${text}`);
    return text ? JSON.parse(text) : null;
  }
}

async function account(username, displayName) {
  try {
    const registered = await call(null, "POST", "/auth/register", {
      username,
      display_name: displayName,
      email: `${username}@example.test`,
      password: PASSWORD,
      device_name: "perf seed",
    });
    return { username, token: registered.token, id: registered.user.id };
  } catch (error) {
    if (!String(error.message).includes("409") && !String(error.message).includes("taken")) throw error;
    const signedIn = await call(null, "POST", "/auth/login", {
      login: `${username}@example.test`,
      password: PASSWORD,
      device_name: "perf seed",
    });
    return { username, token: signedIn.token, id: signedIn.user.id };
  }
}

/** A deterministic, photo-like RGB PNG (smooth waves plus a little seeded grain). */
function picturePng(width, height, seed) {
  let state = seed;
  const random = () => ((state = (state * 1103515245 + 12345) >>> 0) / 2 ** 32);
  const rows = Buffer.alloc((width * 3 + 1) * height);
  for (let y = 0; y < height; y++) {
    const offset = y * (width * 3 + 1);
    rows[offset] = 0;
    for (let x = 0; x < width; x++) {
      const grain = (random() - 0.5) * 18;
      const r = 128 + 100 * Math.sin((x + seed * 40) / 97) + grain;
      const g = 110 + 90 * Math.cos((y - seed * 30) / 71) + grain;
      const b = 140 + 80 * Math.sin((x + y) / 133 + seed) + grain;
      const index = offset + 1 + x * 3;
      rows[index] = Math.max(0, Math.min(255, r));
      rows[index + 1] = Math.max(0, Math.min(255, g));
      rows[index + 2] = Math.max(0, Math.min(255, b));
    }
  }
  const chunk = (type, content) => {
    const length = Buffer.alloc(4);
    length.writeUInt32BE(content.length);
    const typed = Buffer.concat([Buffer.from(type, "ascii"), content]);
    const checksum = Buffer.alloc(4);
    checksum.writeUInt32BE(crc32(typed));
    return Buffer.concat([length, typed, checksum]);
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header[8] = 8; // bit depth
  header[9] = 2; // RGB
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(rows)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

async function upload(token, channelId, fileName, bytes) {
  return call(token, "POST", `/channels/${channelId}/attachments`, new Uint8Array(bytes), {
    "x-mellow-file-name": encodeURIComponent(fileName),
  });
}

const LINES = [
  "Bonjour tout le monde ! On teste les performances ce soir 🌙",
  "Quelqu'un a essayé la nouvelle version sur son téléphone ? 📱",
  "**Important** : pensez à sauvegarder avant la mise à jour, *surtout* si vous avez des pièces jointes.",
  "`cargo build --release` prend environ 4 minutes ici, `npm run build` 5 secondes.",
  "> La simplicité est la sophistication suprême.\nJe suis d'accord avec cette citation.",
  "Voici le correctif :\n```rust\nfn main() {\n    let total: u64 = (1..=10).sum();\n    println!(\"total = {total}\");\n}\n```",
  "Le lien vers la doc : https://example.com/docs/performance/web-client",
  "ok 👍",
  "Je reviens dans 10 minutes ☕",
  "Super, merci ! 🎉🎉",
  "Une phrase un peu plus longue pour voir comment le texte revient à la ligne dans la colonne des messages, avec ~~du texte barré~~ et __du souligné__ au milieu.",
  "Liste des choses à faire :\n- mesurer\n- comprendre\n- optimiser\n- re-mesurer",
  "```js\nconst observer = new PerformanceObserver((list) => {\n  for (const entry of list.getEntries()) console.log(entry.name, entry.duration);\n});\nobserver.observe({ type: \"event\", durationThreshold: 16 });\n```",
  "||spoiler : la fin est surprenante||",
  "Haha 😂😂😂",
  "# Titre de section\nDu texte sous le titre.",
];

const CATEGORIES = [
  { name: "Accueil", channels: ["general", "annonces", "regles", "presentations"] },
  { name: "Discussions", channels: ["bavardage", "jeux-video", "musique", "cinema", "lecture"] },
  { name: "Technique", channels: ["rust", "svelte", "self-hosting", "aide", "bugs"] },
  { name: "Projets", channels: ["mellow", "design", "traductions"] },
  { name: "Communauté", channels: ["evenements", "photos", "memes", "recettes"] },
  { name: "Archives", channels: ["ancien-general", "ancien-projets", "divers"] },
];

const started = Date.now();
const users = [await account("perf.ana", "Ana"), await account("perf.bao", "Bao"), await account("perf.cleo", "Cléo")];
const [ana] = users;

const guild = await call(ana.token, "POST", "/guilds", {
  name: "Perf Lab",
  initial_categories: CATEGORIES.map((category) => ({
    name: category.name,
    channels: category.channels.map((name) => ({ name, topic: `Salon ${name}` })),
  })),
});
const textChannels = guild.channels.filter((channel) => channel.kind === "text");
const categories = guild.channels.filter((channel) => channel.kind === "category");
for (const [index, name] of ["Vocal", "Jeux"].entries()) {
  await call(ana.token, "POST", `/guilds/${guild.id}/channels`, {
    kind: "voice",
    name,
    parent_id: categories[index]?.id ?? null,
  });
}
const general = textChannels.find((channel) => channel.name === "general") ?? textChannels[0];
const invite = await call(ana.token, "POST", `/guilds/${guild.id}/invites`, { max_uses: null, expires_in_seconds: null });
for (const user of users.slice(1)) await call(user.token, "POST", `/invites/${invite.code}`);
console.log(`guild ${guild.id}: ${textChannels.length} text channels, general ${general.id}`);

// Pictures and files go into the big channel at fixed positions, so every run scrolls past them.
const ATTACHMENT_POSITIONS = new Map([
  [40, { name: "coucher-de-soleil.png", bytes: picturePng(1600, 1000, 1) }],
  [150, { name: "capture-ecran.png", bytes: picturePng(1280, 720, 2) }],
  [300, { name: "photo-portrait.png", bytes: picturePng(800, 1200, 3) }],
  [450, { name: "schema.png", bytes: picturePng(1024, 1024, 4) }],
  [220, { name: "journal-serveur.txt", bytes: Buffer.from("2026-12-09T10:00:00Z INFO started\n".repeat(600)) }],
  [480, { name: "notes-de-version.md", bytes: Buffer.from("# Notes\n\n- un point\n- un autre point\n".repeat(80)) }],
]);

const sentIds = [];
for (let index = 0; index < BIG_CHANNEL_MESSAGES; index++) {
  const author = users[index % users.length];
  const attachment = ATTACHMENT_POSITIONS.get(index);
  const attachmentIds = attachment ? [(await upload(author.token, general.id, attachment.name, attachment.bytes)).id] : [];
  const replyTo = index % 9 === 4 && sentIds.length > 3 ? sentIds[sentIds.length - 3] : null;
  const message = await call(author.token, "POST", `/channels/${general.id}/messages`, {
    content: attachment && index % 2 === 0 ? "" : `${LINES[index % LINES.length]} (#${index + 1})`,
    reply_to_id: replyTo,
    nonce: null,
    ...(attachmentIds.length ? { attachment_ids: attachmentIds } : {}),
  });
  sentIds.push(message.id);
  if (index % 50 === 0) console.log(`general: ${index}/${BIG_CHANNEL_MESSAGES} (${Math.round((Date.now() - started) / 1000)} s)`);
}
// A few reactions on recent messages, as a real channel has.
for (const [offset, emoji] of [[1, "👍"], [3, "😂"], [6, "🎉"], [10, "❤️"]]) {
  const messageId = sentIds[sentIds.length - offset];
  for (const user of users.slice(0, 2)) {
    await call(user.token, "PUT", `/channels/${general.id}/messages/${messageId}/reactions/${encodeURIComponent(emoji)}/@me`).catch(
      (error) => console.log(`reaction skipped: ${error.message}`),
    );
  }
}

const otherChannels = textChannels.filter((channel) => channel.id !== general.id).slice(0, OTHER_CHANNELS_WITH_MESSAGES);
for (const channel of otherChannels) {
  for (let index = 0; index < OTHER_CHANNEL_MESSAGES; index++) {
    const author = users[(index + 1) % users.length];
    await call(author.token, "POST", `/channels/${channel.id}/messages`, {
      content: `${LINES[(index * 5) % LINES.length]} (${channel.name} #${index + 1})`,
      reply_to_id: null,
      nonce: null,
    });
  }
}

// The live channel takes the traffic of network.mjs and memory.mjs, so "general" stays the same
// size from one measurement to the next.
const live = textChannels.find((channel) => channel.name === LIVE_CHANNEL_NAME);
for (let index = 0; index < 5; index++) {
  await call(users[index % users.length].token, "POST", `/channels/${live.id}/messages`, { content: `${LINES[index]} (live #${index + 1})`, reply_to_id: null, nonce: null });
}

const conversations = [];
for (const other of users.slice(1)) {
  const conversation = await call(ana.token, "POST", "/users/@me/channels", { recipient_id: other.id });
  for (let index = 0; index < 12; index++) {
    const author = index % 2 ? ana : other;
    await call(author.token, "POST", `/channels/${conversation.id}/messages`, {
      content: `${LINES[(index * 3) % LINES.length]} (DM #${index + 1})`,
      reply_to_id: null,
      nonce: null,
    });
  }
  conversations.push(conversation.id);
}

const seed = {
  origin: ORIGIN,
  guildId: guild.id,
  generalId: general.id,
  bigChannelMessages: BIG_CHANNEL_MESSAGES,
  liveChannelId: live.id,
  liveChannelName: LIVE_CHANNEL_NAME,
  channelIds: textChannels.map((channel) => channel.id),
  conversationIds: conversations,
  inviteCode: invite.code,
  users: users.map(({ username, token, id }) => ({ username, token, id })),
};
writeFileSync(SEED_FILE, JSON.stringify(seed, null, 2));
console.log(`seeded in ${Math.round((Date.now() - started) / 1000)} s → ${SEED_FILE}`);
