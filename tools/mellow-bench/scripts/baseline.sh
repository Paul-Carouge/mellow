#!/usr/bin/env bash
# Every scenario of docs/performance/2026-12/server.md, ROUNDS times, from the seeded snapshot.
# Usage (in WSL or on Linux): tools/mellow-bench/scripts/baseline.sh
# PHASES (default "bytes rest writes fanout storm") picks the phases, in that order.
# Logs one file per scenario in $OUT (default ~/inst-bench/results/<date-time>), each run headed
# by the load average at its start.
set -euo pipefail

instance_directory="${INSTANCE_DIRECTORY:-$HOME/inst-bench}"
bench="${BENCH_BINARY:-$HOME/target-bench/release/mellow-bench}"
rounds="${ROUNDS:-5}"
phases="${PHASES:-bytes rest writes fanout storm}"
out="${OUT:-$instance_directory/results/$(date +%Y%m%d-%H%M%S)}"
# Resumable sessions linger this long after their socket closes; each user may hold 10.
session_expiry_seconds=160
mkdir -p "$out"
cd "$instance_directory"

load_average() { cut -d' ' -f1-3 /proc/loadavg; }
server_pid() { cat "$instance_directory/server.pid"; }
resident_megabytes() { awk '/VmRSS/ {printf "%.1f", $2 / 1000}' "/proc/$(server_pid)/status"; }
note_memory() { echo "$1: RSS $(resident_megabytes) MB (load $(load_average))" | tee -a "$out/memory.txt"; }
measure() {
    local name="$1"
    shift
    echo "== load $(load_average)" >>"$out/$name.txt"
    "$bench" "$@" --pid "$(server_pid)" >>"$out/$name.txt" 2>&1 || echo "FAILED" >>"$out/$name.txt"
}

# Same data for every baseline: the seeded snapshot, restored with the server stopped.
"$instance_directory/instance.sh" stop
rm -rf "$instance_directory/data"
mkdir -p "$instance_directory/data"
cp -a "$instance_directory/seed-snapshot/mellow.db" "$instance_directory/data/"
chmod 700 "$instance_directory/data"
"$instance_directory/instance.sh" start
sleep 5
note_memory "idle after start"

bytes_phase() {
    "$bench" bytes >"$out/bytes-user1.txt" 2>&1
    "$bench" bytes --user 0 --observer 4 --actor 5 >"$out/bytes-user0.txt" 2>&1
}

rest_phase() {
    for round in $(seq 1 "$rounds"); do
        measure ready-user0 ready --user 0 --repeat 5
        for kind in history history-before guild members current-user health; do
            measure "bench-$kind" bench --kind "$kind"
        done
        for kind in read-states my-guilds; do
            measure "bench-$kind-user0" bench --kind "$kind" --user 0
        done
        for kind in history members guild; do
            measure "bench-$kind-gzip" bench --kind "$kind" --gzip
        done
        echo "round $round of the REST reads done (load $(load_average))"
    done
    note_memory "after the REST reads"
}

# Kinds that rotate over every user (their rate limits are per user).
writes_phase() {
    for round in $(seq 1 "$rounds"); do
        measure bench-search bench --kind search --workers 4
        measure bench-acknowledge bench --kind acknowledge --workers 2
        measure bench-acknowledge-8 bench --kind acknowledge --workers 8
    done
    note_memory "after search and read-state writes"
}

fanout_phase() {
    for round in $(seq 1 "$rounds"); do
        measure fanout-0-100 fanout --sockets 0 --rate 100 --duration 10
        measure fanout-0-100-read16 fanout --sockets 0 --rate 100 --duration 10 --read-workers 16
        measure fanout-500-20 fanout --sockets 500 --rate 20 --duration 10
        measure fanout-500-100 fanout --sockets 500 --rate 100 --duration 10
        measure fanout-500-145 fanout --sockets 500 --rate 145 --duration 10
        echo "round $round of the fan-out scenarios done (load $(load_average))"
        # Keeps every user under its 10 sessions (live and resumable).
        sleep "$session_expiry_seconds"
    done
    note_memory "after the fan-out scenarios, sessions expired"
}

storm_phase() {
    for round in $(seq 1 "$rounds"); do
        measure ready-storm-500 ready --storm 500
    done
    note_memory "right after the identify storms"
    sleep "$session_expiry_seconds"
    note_memory "at rest, every session expired"
}

for phase in $phases; do
    "${phase}_phase"
done
echo "results in $out"
