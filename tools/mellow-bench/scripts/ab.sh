#!/usr/bin/env bash
# Interleaved A/B of two server variants on the same data: each round restarts the server as
# variant A, runs every scenario, then does the same as variant B. Usage:
#   ab.sh <label A> <label B>
# with A_SERVER_BINARY / B_SERVER_BINARY (default: the dist build) and A_ENV / B_ENV (for example
# B_ENV="GLIBC_DEFAULTS=1"), ROUNDS (default 3) and SCENARIOS: mellow-bench argument lists
# separated by ";" (default: health, history, members, guild, read-state writes). A restart also
# drops every gateway session, so fan-out scenarios need no pause between them.
set -euo pipefail

instance_directory="${INSTANCE_DIRECTORY:-$HOME/inst-bench}"
bench="${BENCH_BINARY:-$HOME/target-bench/release/mellow-bench}"
default_binary="$HOME/target-bench/dist/mellow-server"
rounds="${ROUNDS:-3}"
scenarios="${SCENARIOS:-bench --kind health;bench --kind history;bench --kind members;bench --kind guild;bench --kind acknowledge --workers 2}"
label_a="${1:?label A}"
label_b="${2:?label B}"
out="${OUT:-$instance_directory/results/ab-$label_a-$label_b-$(date +%H%M%S)}"
mkdir -p "$out"
cd "$instance_directory"

run_variant() {
    local label="$1" binary="$2" environment="$3"
    "$instance_directory/instance.sh" stop >/dev/null
    # shellcheck disable=SC2086 # the environment is a list of NAME=value words
    env $environment SERVER_BINARY="$binary" "$instance_directory/instance.sh" start >/dev/null
    sleep 2
    local pid scenario name
    pid="$(cat "$instance_directory/server.pid")"
    IFS=';' read -ra scenario_list <<<"$scenarios"
    for scenario in "${scenario_list[@]}"; do
        name="$(echo "$scenario" | tr -s ' -' '-' | sed 's/^-//')"
        echo "== load $(cut -d' ' -f1-3 /proc/loadavg)" >>"$out/$label-$name.txt"
        # shellcheck disable=SC2086 # the scenario is a list of arguments
        "$bench" $scenario --pid "$pid" >>"$out/$label-$name.txt" 2>&1 || echo "FAILED" >>"$out/$label-$name.txt"
    done
}

for round in $(seq 1 "$rounds"); do
    run_variant "$label_a" "${A_SERVER_BINARY:-$default_binary}" "${A_ENV:-}"
    run_variant "$label_b" "${B_SERVER_BINARY:-$default_binary}" "${B_ENV:-}"
    echo "round $round done (load $(cut -d' ' -f1-3 /proc/loadavg))"
done
"$instance_directory/instance.sh" stop >/dev/null
SERVER_BINARY="$default_binary" "$instance_directory/instance.sh" start
echo "results in $out"
