# Server and network: reference measurements (2026-12)

Phase 1 of the "total performance" iteration: **measured only, nothing optimised**. Scope:
`mellow-server` (REST, gateway, SQLite) and the bytes a client exchanges with it. The previous
audit (`docs/server-performance-audit.md`, 2026-11-13, lots 1 to 5 and 8 applied) is the starting
point; its load generator was lost, so this one is versioned: `tools/mellow-bench` (README there has
every command). Every number below was observed; estimates say so.

## Summary

1. **A request costs what its SQL round trips cost.** Each statement crosses threads twice (sqlx
   runs every SQLite connection on its own thread); on this WSL 2 machine that is about 40 µs of
   server CPU per context switch, 57 to 71 % of it in the kernel. A history page runs 16 statements
   (3.0 ms of CPU, 1 152 pages/s at 16 workers), `GET /users/@me/read-states` of a user in 28 guilds
   228 (41 ms, 89 requests/s), and that user's identify 236 (38 ms). No query plan scans a table; the
   number of statements grew with each feature and still grows with the number of guilds.
2. **Reads are capped by the 4 reader connections, not by CPU**: the server uses 3.5 of 16 cores
   under any read flood; 8 readers measured 1.3 to 1.8 times the throughput (§2.7).
3. **Sends and fan-out are fine until reads crowd them**: 100 msg/s take p50 2.8 ms alone, 12.1 ms
   while 16 workers read history (the send lock waits for a reader to look up the nonce). 500
   sockets at 145 msg/s get every message, p50 5 ms to the last one, 56 000 frames/s on 1.8 cores.
   The 40 ms tails are Nagle's algorithm: the server never sets `TCP_NODELAY`; with it the slowest
   delivery fell from 46 to 24 ms (§2.7).
4. **Bytes**: a browser's start downloads 32 KB, the desktop's 109 KB (its reqwest asks for no
   gzip), and the 28-guild user's `READY` is 368 KB on every identify that cannot resume (21 KB
   deflated; tungstenite has no permessage-deflate). A resume costs 2 KB.
5. **Memory**: 23 MB idle, 263 MB at the fan-out peak, 240 MB left at rest once every session
   expired.
6. **Method caveat**: WSL 2 sets up only about 90 loopback connections per second when each binds
   its own source address; the first baseline measured that instead of the server for sends. The
   tool now opens every connection before a measured window.

## 1. Environment and method

- **Machine**: Ryzen 7 9800X3D (8 cores, 16 threads), 32 GB, Windows 11; the server runs in WSL 2
  (`Ubuntu-24.04`, kernel 6.18.58.1-microsoft-standard-WSL2, 16 vCPUs, 16 GB, ext4 on a virtual
  disk, mirrored networking), as it only runs on Linux. Other agents built the web, desktop and
  media crates on the same machine during the whole session: each run logs the load average at its
  start, runs are repeated 5 times and the tables give the **median and the range**. Counters
  (bytes, statements, frames) do not depend on load and are the numbers to trust most.
- **WSL 2 is not the owner's host.** Every system call that wakes another thread (futex, socket)
  goes through the hypervisor; the 2026-11 audit ran on bare-metal Linux and spent 5 to 15 times
  less CPU per request on the same routes (§3.1, §6). Compare before and after **on this machine
  only**; the absolute numbers are pessimistic for a real host.
- **Binary**: the published profile, `CARGO_TARGET_DIR=~/target-bench cargo build --profile dist
  -p mellow-server` (fat LTO, one codegen unit, `SQLITE_DEFAULT_MEMSTATUS=0` from
  `.cargo/config.toml`, checked with `strings`), from `origin/main` at `77a3aef2` (v0.60.0), without
  the embedded web client.
- **Instance**: `~/inst-bench` (`mellow-server init`, `listen_address = 127.0.0.1:18090`,
  `registration_mode = "open"`, `guild_creation = "everyone"`, voice on UDP 50090), data on the WSL
  ext4 disk, plain HTTP on loopback, started by `tools/mellow-bench/scripts/instance.sh` with the
  production allocator settings (`MALLOC_MMAP_THRESHOLD_=1048576 MALLOC_TRIM_THRESHOLD_=2097152`,
  as the Docker image) and stopped with SIGINT.
- **Data** (`mellow-bench seed`, 266 s, reproducible): 501 accounts; user 0 owns the main guild
  (50 text channels in 5 categories, every user a member) and 27 more guilds of 50 channels, so it
  sees 28 guilds and 1 540 channels; 30 000 messages of 4 to 18 words in the main guild (one in 20
  with a mention, a code span or an emoji, one in 12 a reply), 600 reactions, read states for users 0 (50 channels) and 1 (10).
  Database 12.9 MB. Each user sends from its own address `127.77.x.y`, so the per-address limits
  apply as with real people, and no rate limit was crossed except where a table says so. A copy
  of the seeded data (`~/inst-bench/seed-snapshot`) is restored before each baseline
  (`scripts/baseline.sh`), so before and after start from the same bytes.
- **Load**: closed loop for REST (16 workers unless stated, 1 s warm-up, 8 s measured), open loop
  for sends (a fixed schedule that does not wait for answers, so latencies include queueing), N
  identified WebSockets timing each `MESSAGE_CREATE` from the moment its POST left. Percentiles are
  nearest-rank over every sample.
- **Server readings** from `/proc/<pid>`: CPU (user and kernel), per thread name (Tokio workers,
  SQLite workers), resident memory sampled every 100 ms, and per request the minor page faults,
  context switches (summed over threads) and read-like and write-like system calls
  (`/proc/<pid>/io`). No `perf`, `gdb` or `strace` in this WSL and no root, so no profile: causes
  come from these counters, the SQL report and the code.
- **Connections are opened before each window**: WSL 2 (mirrored networking) sets up only about
  90 connections per second when each binds its own `127.x.y.z` source address, against any server
  (Python's `http.server` too). A first baseline measured that limit instead of sends; its send,
  fan-out, search and read-state-write numbers were discarded.
- **SQL**: `crates/mellow-server/src/query_report.rs`, an ignored test that opens a migrated
  database whose statements sqlx logs (a test-only twin of `open_encrypted_database`, the
  production one keeps logging off), counts the statements of each route and of an identify, and
  prints `EXPLAIN QUERY PLAN` of each distinct one.

## 2. Reference numbers

Commands are run from `~/inst-bench` with `B=~/target-bench/release/mellow-bench` and
`P=$(cat ~/inst-bench/server.pid)`; `scripts/baseline.sh` runs them all (logs:
`~/inst-bench/results/baseline-2`, summary: `scripts/summarize.py`). "Switches" are context
switches summed over the server's threads, per request.

### 2.1 REST routes (closed loop, 16 workers, 8 s, 5 runs: median and range; load average 2 to 6)

| Route | Answer | Throughput | p50 / p95 / p99 | Server CPU | CPU per request | Kernel share | Switches | Reproduce |
|---|---|---|---|---|---|---|---|---|
| `GET /health` (one `SELECT 1`, the floor) | 34 B | 17 006 /s (15 902 – 17 560) | 0.92 / 1.15 / 1.30 ms | 3.87 cores | 226 µs | 69 % | 4.8 | `$B bench --kind health --pid $P` |
| `GET /users/@me` | 189 B | 15 291 /s (14 154 – 15 741) | 1.03 / 1.25 / 1.38 ms | 3.83 | 250 µs | 66 % | 5.0 | `--kind current-user` |
| `GET /users/@me/guilds` (user 0, 28 guilds) | 1 417 B | 7 766 /s (7 569 – 7 884) | 2.04 / 2.36 / 2.53 ms | 3.76 | 488 µs | 62 % | 10.0 | `--kind my-guilds --user 0` |
| `GET /guilds/{id}` (50 channels) | 12 786 B | 2 099 /s (2 046 – 2 118) | 7.59 / 8.19 / 8.66 ms | 3.65 | 1 740 µs | 63 % | 43 | `--kind guild` |
| same, browser `Accept-Encoding` | 1 349 B gzip | 2 032 /s | 7.84 / 8.48 / 9.07 ms | 3.70 | 1 771 µs | 63 % | 43 | `--kind guild --gzip` |
| `GET /channels/{id}/messages?limit=50` | 15 947 B | 1 152 /s (1 123 – 1 199) | 13.8 / 14.8 / 15.6 ms | 3.55 | 3 010 µs | 57 % | 72 | `--kind history` |
| same, browser `Accept-Encoding` | 2 849 B gzip | 1 132 /s | 14.0 / 15.6 / 17.1 ms | 3.56 | 3 101 µs | 57 % | 72 | `--kind history --gzip` |
| same, 300 messages back (`before=`) | 15 383 B | 1 154 /s (1 124 – 1 214) | 13.8 / 14.7 / 15.3 ms | 3.55 | 3 004 µs | 58 % | 72 | `--kind history-before` |
| `GET /guilds/{id}/members` (501 members) | 72 646 B | 1 298 /s (1 223 – 1 337) | 12.2 / 13.9 / 15.2 ms | 4.23 | 3 243 µs | 42 % | 55 | `--kind members` |
| same, browser `Accept-Encoding` | 9 208 B gzip | 1 261 /s | 12.6 / 14.0 / 15.1 ms | 4.24 | 3 347 µs | 40 % | 55 | `--kind members --gzip` |
| `GET /users/@me/read-states` (user 0, 28 guilds) | 4 001 B | **89 /s** (83 – 90) | **180 / 192 / 200 ms** | 3.62 | **41 479 µs** | 64 % | **1 069** | `--kind read-states --user 0` |
| `POST /guilds/{id}/messages/search` `release` (about a quarter of 30 000 messages), 4 workers | 10 677 B | 108 /s (92 – 111) | 36 / 42 / 48 ms | 2.46 | 22 763 µs | 20 % | 210 | `--kind search --workers 4` |
| `PUT /channels/{id}/read-state`, 2 workers | 204 | 1 310 /s (1 060 – 1 415) | 1.50 / 1.81 / 2.10 ms | 2.24 | 1 709 µs | 71 % | 47 | `--kind acknowledge --workers 2` |
| same, 8 workers (users over 30 per 10 s: 80 % answered 429) | 204 / 429 | 1 520 /s accepted, 8 062 /s answered | 0.53 / 2.98 / 3.27 ms | 3.90 | 484 µs | 65 % | 11 | `--kind acknowledge --workers 8` |

Gzip costs about 3 % of a history page's CPU here (3 101 against 3 010 µs) and divides its bytes
by 5.6; a member list by 7.9; a guild by 9.5.

### 2.2 Sending and gateway fan-out (open loop, 10 s, 5 runs)

Messages round robin over the main guild's 50 channels, senders rotating over 500 users (every
sender's connection opened before the window), each message with a nonce as the web client sends.
"Last client" is the time from the POST leaving to the `MESSAGE_CREATE` reaching the last of the
500 sockets; CPU per frame includes the sends.

| Load | POST p50 / p99 | Last client p50 / p99 | Every delivery p99, max | Frames out | Server CPU | CPU per frame | Switches per send | Reproduce |
|---|---|---|---|---|---|---|---|---|
| 100 msg/s, nobody online | 2.83 / 15.3 ms | | | | 0.28 cores, 3 690 µs per send | | 101 | `$B fanout --sockets 0 --rate 100 --duration 10 --pid $P` |
| same, while 16 workers read history | **12.1 / 24.0 ms** | | | readers: 1 060 pages/s, p50 15.0 ms | 2.80 cores | | | `... --read-workers 16` |
| 20 msg/s, 500 sockets | 3.12 / 7.72 ms | 5.01 / 9.44 ms | 13.6 ms, 16 – 21 ms | 17 327 /s | 0.26 cores | 33.6 µs | 118 | `$B fanout --sockets 500 --rate 20 --duration 10 --pid $P` |
| 100 msg/s, 500 sockets | 2.99 / 16.8 ms | 4.84 / 19.9 ms | 18.4 ms, **39 – 42 ms** | 38 462 /s (13.1 MB/s) | 1.14 cores | 29.5 µs | 124 | `--rate 100` |
| 145 msg/s (the per-channel limits' ceiling), 500 sockets | 3.24 / 31.1 ms | 5.03 / 33.6 ms | 32 ms, 42 – 148 ms | 55 769 /s (19.1 MB/s) | 1.77 cores | 31.7 µs | 125 | `--rate 145` |

No delivery was lost in any run. The fan-out itself is cheap in CPU (under 2 cores for 56 000
frames per second, one serialisation per event, `events.rs:25`, `gateway/session.rs:47`); the
tails are not CPU: every delivery's maximum sits at 39 to 42 ms in 9 of the 10 runs at 100 and
145 msg/s, the signature of Nagle's algorithm meeting the client's delayed ACK (§3.4).

### 2.3 Identify and `READY`

| Case | Identify to `READY` | `READY` size | Reproduce |
|---|---|---|---|
| User 0: 28 guilds, 1 540 channels, 5 identifies × 5 runs | p50 38.5 ms (32.0 – 40.8), p99 42.3 ms | **367 716 B**; gzip-1 33 683 B, gzip-6 21 305 B, permessage-deflate 21 287 B | `$B ready --user 0 --repeat 5 --pid $P` |
| User 1: the main guild only | | 19 178 B on the wire (upgrade included); 2 080 B with permessage-deflate | `$B bytes` |
| 500 users identifying at once (connected and greeted first) | all ready after 600 ms (541 – 706); p50 349 ms, p99 594 ms; 3.7 cores, 4 280 µs and 97 switches per identify | 40 to 58 KB each (presences of everyone online) | `$B ready --storm 500 --pid $P` |

User 0's `READY` is 97 % guilds (358 109 B, 232 B per channel); its channel unreads take 4 651 B,
read states 4 001 B. An identify of user 0 runs 236 SQL statements (§2.6).

### 2.4 Memory (resident, production allocator settings, `memory.txt` of the run)

| State | RSS |
|---|---|
| Started on the seeded data, idle | 22.9 MB |
| After the REST reads (5 rounds) | 58.5 MB |
| After search and read-state writes | 110.5 MB |
| Peak during the fan-out runs (500 sockets, 145 msg/s) | 263 MB |
| After the fan-out runs, every session expired | 243.3 MB |
| After 5 storms of 500 identifies, then 160 s with every session expired | 240.1 MB |

What the run leaves is not given back: 240 MB at rest against 23 MB at start, with the production
allocator settings already applied (the 2026-11 audit found the same, 98 to 110 MB after its
gateway scenario, and left the choice of a periodic `malloc_trim(0)` or another allocator to the
owner).

### 2.5 Bytes a client exchanges

**Start of a web client with a stored session** (`web/src/main.ts` then `lib/client.svelte.ts`:
`GET /users/@me`, the gateway, then for the first guild's first text channel `GET /gifs/settings`,
the member list, the newest history page and its read-state acknowledgement; avatars and the
client's own files left out). "None" is a request without `Accept-Encoding`, as the desktop
client's reqwest sends (no `gzip` feature); "browser" sends `gzip, deflate, br, zstd`. HTTP bytes
are status line, headers and body; gateway bytes are every byte of the socket both ways, upgrade
included (`$B bytes`, `$B bytes --user 0 --observer 4 --actor 5`):

| Step | Request | Answer, none (desktop) | Answer, browser |
|---|---|---|---|
| `GET /users/@me` | 204 B | 337 B | 337 B |
| Gateway upgrade, `HELLO`, `IDENTIFY`, `READY` (user 1: 1 guild of 50 channels) | 273 B | 19 178 B | 19 178 B (2 080 B with permessage-deflate) |
| same, user 0 (28 guilds, 1 540 channels) | 273 B | **367 921 B** | 367 921 B (21 257 B with permessage-deflate) |
| `GET /gifs/settings` | 208 B | 197 B | 197 B |
| `GET /guilds/{id}/members` (501 members) | 228 B | **72 819 B** | 9 404 B |
| `GET /channels/{id}/messages?limit=50` | 240 B | 16 379 B | 3 084 B |
| `PUT /channels/{id}/read-state` | 330 B | 103 B | 103 B |
| **Total, user 1** | 1 483 B | **109 013 B** | **32 303 B** |
| **Total, user 0** | 1 483 B | 457 513 B | 380 821 B |

Request bytes are what this tool sends; a browser adds about 500 B of its own headers and cookie.

**Gateway frames per event** another member online receives (observer user 2, actor user 3, 8
of each; payload is the JSON, wire adds the WebSocket header; "deflate (window)" is what
permessage-deflate with its default 32 KiB window kept between messages would carry, "deflate
(alone)" without it, both computed with flate2 from the real frames):

| Event | Payload | Wire | Deflate (window) | Deflate (alone) |
|---|---|---|---|---|
| `MESSAGE_CREATE` (a 50-character message) | 346 B | 350 B | 58 B | 237 B |
| `TYPING_START` | 155 B | 159 B | 26 B | 119 B |
| `PRESENCE_UPDATE` | 109 B | 111 B | 30 B | 100 B |
| `MESSAGE_REACTION_ADD` / `_REMOVE` | 212 / 215 B | 216 / 219 B | 31 / 24 B | 160 / 165 B |
| `HEARTBEAT_ACK` (client heartbeat: 18 B + 6) | 22 B | 24 B | 7 B | 24 B |

The actor's side: `POST /messages` 379 B up, 445 B down (the answer stays under the 1 KiB gzip
threshold), and its own session receives the same events, its own `MESSAGE_CREATE` (351 B, with
the nonce) and `TYPING_START` included. A read-state acknowledgement produces no frame for a user
with one session.

**Reconnection** of user 3 after missing 5 messages: a resume costs 339 B up and 1 936 B down,
the 5 dispatches replayed, and no REST call. A reconnection that cannot resume costs a new `READY`
(18 491 B) and, as `applyReady` refetches them, the member list (72 819 B, or 9 404 B gzip) and the
open channel's history (16 024 B, or 2 952 B gzip): 107 KB for the desktop, 31 KB for a browser.

### 2.6 SQL statements per request and query plans

`cargo test -p mellow-server --lib query_report -- --ignored --nocapture` (a smaller community: an
owner in 6 guilds of 50 channels, 41 members, 120 messages; one warm-up request each):

| Request | Statements | Distinct | Rows read | Of which |
|---|---|---|---|---|
| `GET /health` | 1 | 1 | 1 | |
| `GET /users/@me` | 1 | 1 | 1 | the session lookup every authenticated request starts with |
| `GET /users/@me/guilds` | 2 | 2 | 7 | |
| `GET /guilds/{id}/members` | 6 | 6 | 44 | session, membership, roles, members, member roles, pictures |
| `GET /guilds/{id}` | 9 | 9 | 60 | roles read twice |
| `PUT /channels/{id}/read-state` | 8 | 8 | 5 | 7 reads then the upsert |
| `POST /channels/{id}/typing` | 9 | 7 | 6 | the channel and its overwrites read twice |
| `GET /channels/{id}/messages` | **16** | 16 | 66 | 6 for polls, checklists, progress bars, role menus, calls and link previews, empty on this page as on most |
| `POST /channels/{id}/messages` | **20** | 17 | 7 | channel and overwrites twice, author pictures twice, and the same 6 empty reads for the answer |
| `POST /guilds/{id}/messages/search` | 20 | 19 | 273 | |
| `GET /users/@me/read-states`, owner of 6 guilds | **52** | 12 | 362 | **8 per guild**: it builds every guild to learn which channels are visible |
| identify, member of 1 guild | 20 | 18 | 175 | the session read twice, the guild list twice |
| identify, owner of 6 guilds | **60** | 18 | 1 030 | **8 per guild** (`get_guild` each): 236 for user 0's 28 guilds |

Every query plan is an index search; the only full scans are of `json_each` arguments and of
FTS5's own index, and the temporary B-trees sort a page (50 rows), one guild's roles, emojis or
overwrites, or its member list (up to the 1 000 listed: `storage/guild_members.rs:38`, sorted by
`username` for every request). As in the previous audit, no index is missing and no route has an
N + 1 over rows; what grows is the number of round trips per request.

### 2.7 Interleaved A/B runs (3 rounds each, same data, measurement builds not committed)

Each round restarts the server as variant A then B on the seeded snapshot
(`scripts/ab.sh`; the variants were one-line changes built in the same target directory and kept
in `~/inst-bench/bin/`, the repository is unchanged).

**8 reader connections instead of 4** (`storage/database.rs:20`), loaded (load average 3 to 10):

| Scenario | 4 readers (`main`) | 8 readers | Change |
|---|---|---|---|
| History page, 16 workers | 1 078 /s, p50 14.7 ms | 1 836 /s, p50 8.5 ms | **× 1.7** |
| Guild | 1 884 /s, p50 8.4 ms | 3 420 /s, p50 4.5 ms | × 1.8 |
| Members (501) | 1 154 /s, p50 13.7 ms | 1 442 /s, p50 10.8 ms | × 1.25 (CPU per request 3 552 → 4 747 µs) |
| Health | 14 615 /s | 19 581 /s | × 1.3 |
| 100 sends/s while 16 workers read history | send p50 14.5 / p99 30.1 ms, readers 854 /s | send p50 8.5 / p99 25.4 ms, readers 1 423 /s | sends × 0.6 latency, readers × 1.7 |

CPU per request does not change (history 3 172 against 3 287 µs): the server simply uses 6.4
cores instead of 3.4. The four readers, not the CPU, cap every read route today.

**`TCP_NODELAY` on every accepted socket** (one `stream.set_nodelay(true)` in
`GuardedAcceptor::accept`, `tls.rs:559`), quiet then loaded:

| Scenario | Without (`main`) | With | |
|---|---|---|---|
| 145 msg/s to 500 sockets: last client p99, every delivery max | 33.1 ms, 46.1 ms | **21.0 ms, 24.4 ms** | tails × 0.6 |
| 100 msg/s to 500 sockets: last client p99, every delivery max | 20.0 ms, 43.8 ms | 18.0 ms, 31.3 ms | |
| p50 of every scenario, history, read-state writes | | | unchanged |

**glibc's default allocator settings against production's** (`GLIBC_DEFAULTS=1`): inconclusive.
The window was loaded (load average 4 to 7) and two rounds of three halved both variants'
throughput; no difference stood above that noise (history 633 against 745 /s, storm p50 773
against 837 ms, both directions). To repeat on a quiet machine.

## 3. Where the costs come from

### 3.1 Thread hops, magnified by WSL 2

Every request's cost follows its count of context switches, not its bytes: `GET /health` (one
`SELECT 1`) takes 226 µs of server CPU with 4.8 switches, `GET /users/@me` 250 µs with 5.0, a guild
1 740 µs with 43, a history page 3 010 µs with 72, and the `read-states` route of user 0 41 ms with
1 069. 57 to 71 % of the server's CPU is spent in the kernel, and the cost per switch is about the
same everywhere (39 to 50 µs of server CPU each; 59 µs for the member list, which also serialises
72 KB). Each SQL statement crosses threads twice: sqlx runs
every SQLite connection on its own worker thread, so a statement is a message to that thread and a
wake-up back (`sqlx-sqlite`'s connection worker), and each `&self.database` call also acquires a
pool connection. On this hypervisor a cross-core wake-up is expensive; on bare metal the 2026-11
audit measured a history page at about 590 µs and `/health` at about 15 µs, 5 to 15 times less.
Both environments agree on what to cut: round trips.

Reads are capped by the reader pool, not by CPU: with 4 readers (`storage/database.rs:20`, set by
ADR-0024 before `SQLITE_DEFAULT_MEMSTATUS=0` removed the global allocation lock), 16 workers keep
every reader busy and the server at 3.5 to 4.2 cores out of 16; with 8 readers the same routes run
1.3 to 1.8 times faster (§2.7).

### 3.2 Statements per request (§2.6)

- **History page, 16 statements** (`domain/messages.rs:866-889`, then `messages_for_viewer` at
  `:893-918`): the session, the channel, its overwrites, the membership and roles (the permission
  check), the page (`storage/messages.rs`), attachments, author pictures and reactions, then six
  reads that return nothing on almost every page: polls (`:914`), checklists, progress bars and
  role menus (`checklists::fill_trackers`), calls and link previews (`:917`). The 2026-11 audit
  counted about 11; each feature since added one. Every read takes its own pool connection, so a
  page also sees up to 16 snapshots.
- **Send, 20 statements** (`domain/messages.rs:614-700`): the channel and its overwrites are read
  twice, the author's pictures twice (`:657` and in the answer's fill), and the answer runs the same
  six empty reads. Under the instance-wide send lock (`:658`) the nonce lookup (`:661`) and the reply
  check (`:666`) wait for a reader connection.
- **`GET /users/@me/read-states`, 8 statements per guild** (`domain/messages.rs:1103` calls
  `Guilds::visible_channel_ids`, `domain/guilds/channels.rs:195-208`, which builds each guild with
  `get_guild`, `domain/guilds.rs:469`: membership, member roles, channels, overwrites, roles, emojis,
  sounds, join sound). For user 0 that is 228 statements and 41 ms of CPU per request; 16 workers
  get 89 requests per second out of 3.6 cores. Neither client calls this route today
  (`mellow-client-core` has a method, `rest/accounts.rs:161`, nothing uses it), but any account can.
- **Identify, 8 statements per guild** (`gateway/mod.rs:611-612`, `get_guild` per guild), plus the
  session read twice (`:490`, `:505`) and the guild list twice (`:528`, `:539`, the second closing a
  race on purpose). 236 statements for user 0; the 2026-11 audit's Lot 6 ("fewer round trips for
  `READY`") is still open.

### 3.3 Sends behind a busy reader pool

100 sends per second alone take p50 2.83 ms; with 16 workers reading history they take 12.1 ms
(p99 24 ms), and history slows from 1 152 to 1 060 pages/s. The send lock is held while the nonce
lookup and the reply check queue for one of the 4 readers the history workers keep busy
(`domain/messages.rs:658-668`). The web client sends a nonce with every message, so every send
pays it. With 8 readers the same scenario gives 8.5 ms (§2.7).

### 3.4 `TCP_NODELAY` is never set

The plain-HTTP server uses axum-server's `DefaultAcceptor` (`tls.rs:277`), which leaves Nagle's
algorithm on (its `NoDelayAcceptor` sets `TCP_NODELAY`, axum-server 0.8.0 `accept.rs:63`); the TLS
path's rustls-acme acceptor (`tls.rs:222`) does not set it either, and `GuardedAcceptor::accept`
(`tls.rs:559`) never does. A gateway socket that sends a second frame before the client acknowledged
the first waits for that acknowledgement, which a client delays by up to 40 ms on Linux and 200 ms
on Windows. Measured on loopback: the slowest deliveries sit at 39 to 46 ms in 9 of 10 fan-out runs
at 100 and 145 msg/s, and fall to 24 ms with `TCP_NODELAY` (§2.7). On a real link every burst
(a `READY` followed by dispatches, a message and its reactions) can wait a round trip more.

### 3.5 Unexplained: a 15 to 20 ms tail on writes

Sends at 20 to 100 msg/s have a p99 of 8 to 17 ms and a maximum near 20 ms for a p50 near 3 ms,
with nobody online, on the WSL disk and on tmpfs alike (so not `fsync`), with and without
`TCP_NODELAY`. A read-state write's p99 is 2.1 ms at 2 workers, so the tail is specific to sends
(their transaction writes about 60 times per send, FTS5 index included). Not explained without a
profiler; to look at with `perf` on a Linux host.

### 3.6 Bytes

- The desktop client asks for no compression: the workspace's reqwest has no `gzip` feature
  (`Cargo.toml`, `reqwest = { features = ["rustls", "json", "http2", "query"] }`), so its start
  downloads 109 KB where a browser downloads 32 KB, and each guild opened costs 72.8 KB of member
  list instead of 9.4 KB.
- The gateway compresses nothing: tungstenite 0.29 (axum's) and 0.30 (the clients') have no
  permessage-deflate (§4). User 0's `READY` is 368 KB on every identify that cannot resume.
- The server gzips with `Compression::fast()` (`http/compression.rs:126`, flate2's Rust backend):
  2 849 B for a history page where level 6 would give about 2 020 B (−29 %), members 9 208 → about
  8 400 B (−9 %), guild 1 349 → about 1 160 B (−14 %) (zlib level 6 on the same JSON; its CPU cost
  was not measured).
- Defaults and repeats in the JSON (computed on the served answers): leaving out `null`
  `reply_to_id`, `edited_at_unix_milliseconds` and `nonce`, `pinned: false`, the per-message
  `channel_id` and the deprecated `username` alias would make a history page 44 % smaller
  uncompressed but only 11 % smaller gzipped; a member list 26 % / 18 %; a guild 25 % / 5 %.
- Each event also goes to the sender's own sessions: a `TYPING_START` (155 B) per typing burst comes
  back to the typist.

## 4. What the libraries support (checked)

- **permessage-deflate**: not in tungstenite. Its README (Context7, `/snapview/tungstenite-rs`):
  "There is no support for permessage-deflate at the moment"; in the registry sources of 0.29.0 and
  0.30.0 the extension appears only in a header-parsing test (`handshake/headers.rs`). Compressing
  the gateway therefore means application-level compression (a binary frame carrying a compressed
  payload, as Discord's `compress=zlib-stream`), or another WebSocket implementation.
- **reqwest 0.13 `gzip` feature** (Context7, docs.rs `ClientBuilder::gzip`): when on, requests get
  `Accept-Encoding: gzip` and answers are decompressed, on by default once the feature is enabled;
  `no_gzip()` turns it off per client. Cargo features unify across the workspace: enabling it for
  the desktop also enables it for the server's link-preview client, which reads by chunk with caps
  (`domain/link_previews/fetcher.rs:20-24`, `:380`), so a decompressed body stays bounded, and for
  this tool, which calls `no_gzip()` to keep counting bytes as they cross the wire. The crates it
  needs (`tower-http`'s decompression, `async-compression`) are already in `Cargo.lock`.

## 5. Candidate gains, ranked

Gain estimates without a measurement say "est."; "decision" marks what needs the owner (protocol
`/api/v1` or gateway `v=1`, storage format, heavy dependency, ADR).

| # | Change | Gain | Cost | Risk | Decision |
|---|---|---|---|---|---|
| 1 | `TCP_NODELAY` on every accepted socket (`tls.rs:559`, one line) | measured: fan-out tails p99 33 → 21 ms, max 46 → 24 ms at 145 msg/s; on real links up to a delayed ACK (40 ms Linux, 200 ms Windows) per burst | trivial | very low (more small packets) | no |
| 2 | 8 reader connections, or derived from the host's cores (`storage/database.rs:20`) | measured: history × 1.7, guild × 1.8, members × 1.25, sends under read load p50 14.5 → 8.5 ms | trivial | each reader may keep a 32 MiB page cache (`PAGE_CACHE_SIZE_PRAGMA`, `:26`): up to +128 MB on a 2 GB host; size the cache with it | amends ADR-0024 |
| 3 | Skip the six empty reads of a history page and an answer (flags from the page query) and read one request on one reader connection (audit Lot 7) | est. history 16 → 10 statements, about −35 % CPU per page here (switches 72 → about 45), −2 to −4 statements per send; one snapshot per page | medium (storage functions over one connection) | low | no |
| 4 | `GET /users/@me/read-states`: visible channels from batched reads, the permission function unchanged (ADR-0007) | est. 228 → about 10 statements for user 0, × 20 on that route; removes a cheap way for one account to occupy 3.6 cores | small to medium | low | no |
| 5 | Desktop: reqwest `gzip` feature | measured bytes: start 109 → 32 KB (user 1), member list 72.8 → 9.4 KB, history page 16.4 → 3.1 KB | trivial (feature, no new crate; `cargo deny`) | low (unified feature, checked above) | dependency feature, desktop's zone |
| 6 | `READY` without per-guild reads: channels, overwrites, roles, emojis and sounds of all guilds in one query each (audit Lot 6) | est. user 0: 236 → about 20 statements, identify 38 ms → about 10 ms; storms: less than 4.3 ms of CPU per identify | medium | medium (keep the race-closing re-read) | no |
| 7 | Compressed gateway: `READY` as a gzip binary frame on a flag at identify, later a zlib stream for every frame | measured bytes: user 0's `READY` 368 → 21 KB (÷ 17), user 1's 19 → 2 KB; with a kept window events ÷ 6 (`MESSAGE_CREATE` 346 → 58 B), fan-out 19 → about 3 MB/s at 145 msg/s × 500 | medium (both clients) | a zlib stream keeps a deflate state per socket (about 256 KiB at level 6, est. 2.5 GB at the 10 000-socket cap) unless its window shrinks | **yes**: gateway `v=1` change, both clients |
| 8 | Nonce lookup and reply check on the writer connection inside the send lock, not on a reader (`domain/messages.rs:658-668`) | est. sends under read load back near their 2.8 ms p50 (12.1 ms today with 4 readers) | small | low to medium (ordering of concurrent retries must hold) | no |
| 9 | gzip level 6 for listed answers (`http/compression.rs:126`) | est. bytes: history −29 %, guild −14 %, members −9 %; CPU to measure | trivial | low | no |
| 10 | Memory after bursts: periodic `malloc_trim(0)` or another allocator | 240 MB at rest after the run against 23 MB at start | small | `unsafe` FFI or a dependency | **yes** (open since the 2026-11 audit) |
| 11 | Leaner JSON (no `null`/`false` defaults, no per-message `channel_id`, drop the `username` alias) | measured: history −44 % plain, −11 % gzipped; members −26 % / −18 % | medium | client compatibility | **yes**: `/api/v1` and gateway payloads |
| 12 | A member list sent in pages or lazily (only what is on screen) | 72.8 KB and 3.2 ms of CPU per guild opened at 500 members, more beyond | large | medium | **yes**: protocol, both clients |

Not worth it now: the fan-out path (one serialisation per event, 30 µs of CPU per delivered frame
here including the send, under 2 cores at 56 000 frames/s), indexes (every plan is an index
search), search (CPU-bound in FTS5, 108 searches/s at 4 workers, capped per user).

## 6. Compared with the 2026-11 audit

Same data shape (500 accounts, 50 channels, about 30 000 messages, a 28-guild user), different
machine (WSL 2 here, bare metal there), so only ratios and counters compare:

- Per request the server spends 5 to 15 times more CPU here; the share in the kernel (57 to 71 %)
  says where. The audit's after-fix history rate (6 800 pages/s) is out of reach on this machine
  with 4 readers (1 152 /s), 1 836 /s with 8.
- History pages read 16 statements instead of about 11 (new features), identify and `read-states`
  still scale with the number of guilds.
- `READY` of the 28-guild user grew from 262 KB to 368 KB (1 540 channels with 5 categories per
  guild here against 1 400 channels, and fields added since).
- Fan-out: 1.8 cores for 56 000 frames/s here against 0.9 core for 72 000 there; no loss, p50
  delivery 5 ms; the tails are Nagle's (§3.4), not CPU.

## 7. Reproducing

`tools/mellow-bench/README.md` has every command. In short, in WSL from the repository:

```bash
CARGO_TARGET_DIR=~/target-bench cargo build --profile dist -p mellow-server
CARGO_TARGET_DIR=~/target-bench cargo build --release -p mellow-bench
OUT=~/inst-bench/results/after bash tools/mellow-bench/scripts/baseline.sh   # about 55 minutes
python3 tools/mellow-bench/scripts/summarize.py ~/inst-bench/results/after
cargo test -p mellow-server --lib query_report -- --ignored --nocapture
```

The reference logs of this report are in `~/inst-bench/results/baseline-2` (and the A/B runs in
`ab-readers8`, `ab-nodelay`, `ab-malloc`); `baseline-1` is an earlier run whose send, fan-out,
search and read-state-write numbers are wrong (they measured WSL's connection set-up, see the
README's pitfalls) and is kept only for its REST reads, which agree with `baseline-2`.

## 8. After the hot-path changes (2026-12-10)

`perf/server-hot-paths` (TCP_NODELAY, readers following the cores, the extras probe; the gzip of
the desktop client does not change the server) against `main` 77a3aef2, both `dist` builds,
`scripts/ab.sh main hotpaths` with `ROUNDS=3`, interleaved on the seeded snapshot, load average 4
to 5 (WSL 2, 16 hardware threads, so 8 readers). Medians of the three rounds:

| Scenario | `main` | After | Change |
|---|---|---|---|
| History page, 16 workers | 1 096 /s, p50 14.56 ms, p99 17.16 ms | 2 864 /s, p50 5.55 ms, p99 6.83 ms | × 2.6 |
| History, server CPU per request | 3 241 µs | 2 402 µs | −26 % (16 → 11 statements) |
| Guild | 1 815 /s, p50 7.66 ms | 3 765 /s, p50 4.12 ms | × 2.1 |
| Members (501) | 1 128 /s, p50 13.92 ms | 1 596 /s, p50 9.89 ms | × 1.4 |
| Health | 14 742 /s | 27 981 /s | × 1.9 |
| 100 sends/s behind 16 history readers: send p50 / p99 | 12.53 / 31.38 ms | 8.70 / 31.17 ms | |
| same: readers | 1 014 /s, p50 15.47 ms | 1 761 /s, p50 7.93 ms | × 1.7 |
| 145 msg/s to 500 sockets: last client p99, slowest delivery | 41.14 ms, 81.66 ms | 19.01 ms, 25.99 ms | tails × 0.5 |

Query report (`query_report`, statements per request): history page 16 → 11, send 20 → 15,
search 20 → 15. The desktop client now asks for gzip: a start 109 → 32 kB (`bytes`).
