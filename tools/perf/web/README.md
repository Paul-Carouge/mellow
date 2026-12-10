# Web client performance scripts

Measure the web client (`web/`) served by a local `mellow-server`, through Chrome DevTools
Protocol on Playwright's `chrome-headless-shell`. Plain Node (26), no npm dependency: Lighthouse
runs through `npx lighthouse@12.8.2`. Results and the method: `docs/performance/2026-12/web.md`.

Every script refuses an `ORIGIN` that is not `127.0.0.1` or `localhost`.

## 1. A dedicated instance (WSL)

```bash
# Windows, in the repository
cd web && npm ci && npm run build && cd ..
# WSL (Ubuntu-24.04, user dev), from the same checkout under /mnt/c/...
CARGO_TARGET_DIR=~/target-webperf cargo build --release -p mellow-server --features web-client
mkdir -p ~/inst-webperf/bin && cp ~/target-webperf/release/mellow-server ~/inst-webperf/bin/
cd ~/inst-webperf && ./bin/mellow-server init --config mellow.toml --data-directory ~/inst-webperf/data \
  --master-key-file ~/inst-webperf/keys/master.key --listen-address 127.0.0.1:18082 --registration-mode open
# in mellow.toml: guild_creation = "everyone", and append
#   [link_previews]
#   enabled = false      # no outbound fetches, deterministic rows
#   [voice]
#   udp_port = 50082     # leaves the other instances' port alone
systemd-run --user --unit mellow-webperf --working-directory=$HOME/inst-webperf \
  $HOME/inst-webperf/bin/mellow-server serve --config mellow.toml
curl -s 127.0.0.1:18082/ | grep -o 'index-[^"]*'   # the embedded client is the one just built
```

Keep one WSL session open (`Start-Process wsl.exe -ArgumentList '-d','Ubuntu-24.04','-u','dev','-e','sleep','infinity' -WindowStyle Hidden`),
otherwise WSL stops the distribution and the server with it. One `CARGO_TARGET_DIR` per worktree
(see `docs/development-notes.md`). Stop it with `systemctl --user stop mellow-webperf` (a transient unit: start it again with the same `systemd-run` line).

## 2. Seed (once per instance, about 5 minutes)

```bash
ORIGIN=http://127.0.0.1:18082 node tools/perf/web/seed.mjs
```

Writes `tools/perf/web/.seed.json` (tokens, ids; gitignored); keep a copy next to the instance
(`~/inst-webperf/seed.json` for the one of December 2026) and copy it back instead of seeding the
same instance twice, which would create a second server. Three accounts (`perf.ana`, `perf.bao`,
`perf.cleo`, password in the script), server "Perf Lab" with 6 categories, 24 text and 2 voice
channels, 520 messages in `general`, 15 in 11 other channels, 5 in the live channel `evenements`,
two direct conversations. The scripts sign in as `perf.ana` with her session cookie.

## 3. Measure

`ORIGIN` defaults to `http://127.0.0.1:18082`. Outputs go to `tools/perf/web/out/` (gitignored):
a Markdown table on stdout and a JSON file per script.

| Script | What | Time |
|---|---|---|
| `node tools/perf/web/lighthouse.mjs --runs=3` | Lighthouse performance, mobile and desktop, signed-in shell and sign-in page, devtools throttling (`--throttling=simulate` for the other mode, `--only=mobile-shell,...`) | ~10 min |
| `node tools/perf/web/interactions.mjs --runs=5` | INP and per-action interaction latency (channel switch, User settings, message menu, typing, emoji picker), desktop CPU ×1 and phone CPU ×4 | ~6 min |
| `node tools/perf/web/bundle.mjs --runs=5 --attribute` | chunk sizes (raw, gzip, brotli), first-render set, files fetched at start, JS and CSS coverage, main-thread time at start; `--attribute` builds once more with sourcemaps (in `web/node_modules/.perf-sourcemapped-dist`, removed after) and attributes the largest chunks to modules | ~3 min |
| `node tools/perf/web/memory.mjs` | heap and DOM after load, 10 channels, 5 min at rest, 30 min receiving a message every 10 s (`--idle-minutes`, `--busy-minutes`) | ~40 min |
| `node tools/perf/web/scroll.mjs --runs=5` | frame intervals scrolling the whole `general` history up and down, desktop CPU ×1 and ×4, phone CPU ×4 (`--only=desktop4`, `--without-row-hover` diagnostic) | ~20 min |
| `node tools/perf/web/network.mjs --runs=5` | bytes and requests: cold and warm start, gateway reconnection, per message received; `Content-Encoding` of every response | ~5 min |
| `node tools/perf/web/animations.mjs --runs=5` | idle cost over 60 s (main thread, timers, rAF, compositor frames) and per-frame cost of dialog, navigator and channel transitions | ~15 min |

`network.mjs` and `memory.mjs` post into the live channel, never into `general`, so the other
scripts always see the same history. Reading state still changes between runs (the first run sees
unread badges); compare runs after the first. Run timing scripts on a quiet machine: CPU throttling
multiplies any background load.

## Traps

- Event Timing durations include the wait for the headless shell's next presented frame, which it
  produces irregularly under CPU throttling: `interactions.mjs` also reports the main-thread part
  (input delay + processing) and a no-op floor.
- The phone navigator (a modal `<dialog>`) stays open under User settings; Esc closes it afterwards.
- Menus, pickers and the navigator are popovers or `<dialog>`s: "open" means a new
  `dialog[open]` or `:popover-open` element appeared.
- Lighthouse's `--extra-headers` cookie never reaches the WebSocket: the cookie is set in the
  browser with `Network.setCookie` and Lighthouse attaches to it (`--port`, `--disable-storage-reset`).
