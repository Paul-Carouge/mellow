#!/usr/bin/env bash
# Starts, stops and checks the isolated bench instance (tools/mellow-bench/README.md).
# Usage: instance.sh start|stop|status|pid
# INSTANCE_DIRECTORY (default ~/inst-bench) and SERVER_BINARY (default
# ~/target-bench/dist/mellow-server) select another instance or build.
set -euo pipefail

instance_directory="${INSTANCE_DIRECTORY:-$HOME/inst-bench}"
server_binary="${SERVER_BINARY:-$HOME/target-bench/dist/mellow-server}"
pid_file="$instance_directory/server.pid"
health_url="http://127.0.0.1:18090/api/v1/health"

is_running() {
    [[ -f "$pid_file" ]] && kill -0 "$(cat "$pid_file")" 2>/dev/null
}

case "${1:-}" in
start)
    if is_running; then
        echo "already running, pid $(cat "$pid_file")"
        exit 0
    fi
    # The memory settings the Docker image and the README's systemd unit use in production;
    # GLIBC_DEFAULTS=1 leaves them out (an A/B of their cost).
    allocator_settings=(MALLOC_MMAP_THRESHOLD_=1048576 MALLOC_TRIM_THRESHOLD_=2097152)
    if [[ "${GLIBC_DEFAULTS:-0}" == 1 ]]; then allocator_settings=(); fi
    env "${allocator_settings[@]}" RUST_LOG=warn \
        nohup "$server_binary" serve --config "$instance_directory/mellow.toml" \
        >>"$instance_directory/server.log" 2>&1 &
    echo $! >"$pid_file"
    for _ in $(seq 1 100); do
        if curl -fsS "$health_url" >/dev/null 2>&1; then
            echo "started, pid $(cat "$pid_file")"
            exit 0
        fi
        sleep 0.1
    done
    echo "the server did not answer $health_url within 10 s; see $instance_directory/server.log" >&2
    exit 1
    ;;
stop)
    if ! is_running; then
        echo "not running"
        exit 0
    fi
    pid="$(cat "$pid_file")"
    # SIGINT: the server closes its SQLCipher pools before exiting (ADR-0006).
    kill -INT "$pid"
    for _ in $(seq 1 300); do
        kill -0 "$pid" 2>/dev/null || { rm -f "$pid_file"; echo "stopped"; exit 0; }
        sleep 0.1
    done
    echo "pid $pid still running after 30 s" >&2
    exit 1
    ;;
status)
    if is_running; then echo "running, pid $(cat "$pid_file")"; else echo "not running"; fi
    ;;
pid)
    is_running && cat "$pid_file"
    ;;
*)
    echo "usage: $0 start|stop|status|pid" >&2
    exit 2
    ;;
esac
