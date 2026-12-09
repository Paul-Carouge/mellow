# mellow-bench

Load generator and byte counter for `mellow-server`, used by the performance reports in
`docs/performance/` (method and reference numbers: `docs/performance/2026-12/server.md`).
Linux only for the server readings (`/proc`); it only ever talks plain HTTP to a loopback instance.

**Never point it at a real instance**: `seed` creates hundreds of accounts and tens of thousands
of messages.

## The instance

An isolated instance in WSL or on Linux, on `127.0.0.1:18090`, data on the Linux disk, built with
the profile the release publishes:

```bash
# From the repository (a Windows checkout is fine under /mnt/c):
CARGO_TARGET_DIR=~/target-bench cargo build --profile dist -p mellow-server
CARGO_TARGET_DIR=~/target-bench cargo build --release -p mellow-bench

mkdir -p ~/inst-bench
~/target-bench/dist/mellow-server init --config ~/inst-bench/mellow.toml \
  --data-directory ~/inst-bench/data --master-key-file ~/inst-bench/keys/master.key \
  --listen-address 127.0.0.1:18090 --registration-mode open
sed -i 's/guild_creation = "administrators"/guild_creation = "everyone"/' ~/inst-bench/mellow.toml
printf '\n[voice]\nudp_port = 50090\n' >> ~/inst-bench/mellow.toml
cp tools/mellow-bench/scripts/instance.sh ~/inst-bench/

~/inst-bench/instance.sh start     # production's malloc settings; pid in ~/inst-bench/server.pid
cd ~/inst-bench && ~/target-bench/release/mellow-bench seed     # about 4.5 min
~/inst-bench/instance.sh stop      # SIGINT, the server closes SQLCipher cleanly
```

`seed` signs up 501 users (`bench0000` to `bench0500`), each from its own address
`127.77.x.y` so per-address limits apply as with real people; user 0 owns the main guild (50 text
channels, every user a member) and 27 more guilds of 50 channels; 30 000 messages of 4 to 18 words
(some with mentions, replies, code spans, emoji) at 140/s, 600 reactions, read states for users 0 and 1. It
writes `bench-state.json` (tokens, ids). Keep a copy of the seeded data to restart from it:
`cp -a ~/inst-bench/data ~/inst-bench/seed-snapshot` (the 2026-12 baseline has one, with its state
file inside).

## Measuring

The whole reference run, 5 rounds of every scenario from the seeded snapshot (about 55 minutes),
then its medians and ranges:

```bash
OUT=~/inst-bench/results/after bash tools/mellow-bench/scripts/baseline.sh
python3 tools/mellow-bench/scripts/summarize.py ~/inst-bench/results/after
```

`PHASES="rest writes"` (any of `bytes rest writes fanout storm`) and `ROUNDS=3` shorten it. One
scenario by hand, from `~/inst-bench` (the state file is read from the current directory), with
the server's pid so its CPU, memory and kernel counters are read in `/proc`:

```bash
B=~/target-bench/release/mellow-bench; P=$(cat ~/inst-bench/server.pid)

# REST routes, closed loop, 16 workers, 8 s after 1 s of warm-up (add --gzip for a browser's Accept-Encoding)
$B bench --kind history --pid $P
$B bench --kind history-before --pid $P
$B bench --kind guild --pid $P
$B bench --kind members --pid $P
$B bench --kind read-states --user 0 --pid $P
$B bench --kind my-guilds --user 0 --pid $P
$B bench --kind search --workers 4 --pid $P
$B bench --kind acknowledge --workers 2 --pid $P
$B bench --kind health --pid $P

# Sending and gateway fan-out (open loop): nobody online, then 500 sockets
$B fanout --sockets 0 --rate 100 --pid $P
$B fanout --sockets 500 --rate 20 --pid $P
$B fanout --sockets 500 --rate 100 --pid $P
$B fanout --sockets 500 --rate 145 --pid $P
# Sends while 16 workers read history (the single writer behind a busy reader pool)
$B fanout --sockets 0 --rate 100 --read-workers 16 --pid $P

# Identify: the 28-guild user, and 500 users at once
$B ready --user 0 --repeat 5 --pid $P
$B ready --storm 500 --pid $P

# Bytes a client exchanges: start, events by type, reconnection with and without resume
$B bytes
$B bytes --user 0 --observer 4 --actor 5
```

Each run prints throughput, latency percentiles (nearest rank, by sorting), bytes per answer, and
the server's CPU (cores, share spent in the kernel, cores per thread name, microseconds per request
or frame), resident memory (start, end, peak) and kernel counters per request (minor page faults,
context switches summed over threads, read-like and write-like system calls from `/proc/<pid>/io`).
Repeat a timed run at least 5 times and keep the median and range; note the load average.

`scripts/ab.sh` compares two server builds or environments, interleaved on the same data, for
example production's allocator settings against glibc's defaults, or another build:

```bash
B_ENV="GLIBC_DEFAULTS=1" bash tools/mellow-bench/scripts/ab.sh production-malloc glibc-defaults
B_SERVER_BINARY=~/inst-bench/bin/mellow-server-variant bash tools/mellow-bench/scripts/ab.sh main variant
```

### Pitfalls

- **New connections are slow in WSL 2**: with mirrored networking, connections that each bind their
  own `127.x.y.z` source address are set up at only about 90 per second, whatever the server
  (Python's `http.server` too). Every client therefore opens its connection before a measured window
  (`instance::open_connections`); the "clients ready in" line of `fanout` still includes it and is
  not a server number.
- Rate limits shape the scenarios: 10 messages per user per 10 s and 30 per channel per 10 s (so 145
  messages/s over 50 channels is the ceiling), 30 searches per user per 30 s and 30 read-state
  writes per user per 10 s (those two kinds rotate over every user), 10 gateway connections per
  address per 10 s, 10 sessions (live or resumable) per user: `baseline.sh` waits 160 s between
  fan-out rounds so resumable sessions expire.
- Messages sent by `fanout` carry a nonce unique to the run, as the web client's do; a repeated nonce
  would be answered with the earlier message and no event.
- The database grows with every `fanout` run (about 1 000 messages per run at 100/s): restore the
  snapshot (`baseline.sh` does) before comparing.

## SQL statements and query plans

`crates/mellow-server/src/query_report.rs` counts the SQL statements of each hot route and of an
identify, and prints the `EXPLAIN QUERY PLAN` steps that scan or sort:

```bash
cargo test -p mellow-server --lib query_report -- --ignored --nocapture
```
