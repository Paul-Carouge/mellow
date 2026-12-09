#!/usr/bin/env python3
"""Medians and ranges of the runs `baseline.sh` logged: one line per scenario and metric.

Usage: summarize.py <results directory>
"""

import re
import statistics
import sys
from pathlib import Path

# Metric name, then a pattern whose first group is the number.
METRICS = [
    ("load", r"^== load ([\d.]+)"),
    ("throughput/s", r"throughput=([\d.]+)/s"),
    ("p50 ms", r"\blatency n=\d+ p50=([\d.]+)ms"),
    ("p95 ms", r"\blatency n=\d+ p50=[\d.]+ms p95=([\d.]+)ms"),
    ("p99 ms", r"\blatency n=\d+ p50=[\d.]+ms p95=[\d.]+ms p99=([\d.]+)ms"),
    ("body B", r"body=([\d.]+) B/answer"),
    ("server cores", r"server cpu=([\d.]+) cores"),
    ("kernel %", r", ([\d.]+) % in the kernel"),
    ("cpu us/request", r"cpu/request=([\d.]+)us"),
    ("POST p50 ms", r"POST statuses: .* latency n=\d+ p50=([\d.]+)ms"),
    ("POST p99 ms", r"POST statuses: .* latency n=\d+ p50=[\d.]+ms p95=[\d.]+ms p99=([\d.]+)ms"),
    ("last client p50 ms", r"delivery to the last client n=\d+ p50=([\d.]+)ms"),
    ("last client p99 ms", r"delivery to the last client n=\d+ p50=[\d.]+ms p95=[\d.]+ms p99=([\d.]+)ms"),
    ("incomplete", r"incomplete=(\d+)"),
    ("every delivery p99 ms", r"every delivery n=\d+ p50=[\d.]+ms p95=[\d.]+ms p99=([\d.]+)ms"),
    ("every delivery max ms", r"every delivery n=\d+ .* max=([\d.]+)ms"),
    ("POST max ms", r"POST statuses: .* max=([\d.]+)ms"),
    ("frames/s", r"frames out=([\d.]+)/s"),
    ("cpu us/frame", r"MESSAGE_CREATE \(sends included\)=([\d.]+)us"),
    ("cpu us/send", r"cpu/send=([\d.]+)us"),
    ("readers/s", r"history readers during the sends\n  throughput=([\d.]+)/s"),
    ("readers p50 ms", r"history readers during the sends\n  throughput=[\d.]+/s statuses: .* latency n=\d+ p50=([\d.]+)ms"),
    ("identify p50 ms", r"identify to READY: n=\d+ p50=([\d.]+)ms"),
    ("identify p99 ms", r"identify to READY: n=\d+ p50=[\d.]+ms p95=[\d.]+ms p99=([\d.]+)ms"),
    ("all ready ms", r"all ready after ([\d.]+) ms"),
    ("storm p50 ms", r"failures=\d+; identify to READY n=\d+ p50=([\d.]+)ms"),
    ("storm p99 ms", r"failures=\d+; identify to READY n=\d+ p50=[\d.]+ms p95=[\d.]+ms p99=([\d.]+)ms"),
    ("cpu us/identify", r"cpu/identify=([\d.]+)us"),
    ("rss peak MB", r"peak=([\d.]+)MB"),
    ("switches/unit", r"per (?:request|send|identify): faults=[\d.]+ switches=([\d.]+)"),
    ("read calls/unit", r"per (?:request|send|identify): .* reads=([\d.]+)"),
    ("write calls/unit", r"per (?:request|send|identify): .* writes=([\d.]+)"),
]


def runs_of(text):
    return [run for run in re.split(r"(?m)^(?=== load )", text) if run.strip()]


def main():
    directory = Path(sys.argv[1])
    for path in sorted(directory.glob("*.txt")):
        runs = runs_of(path.read_text())
        if len(runs) < 2 and not path.name.startswith(("bench", "fanout", "ready")):
            continue
        print(f"{path.stem} ({len(runs)} runs)")
        for name, pattern in METRICS:
            values = []
            for run in runs:
                match = re.search(pattern, run, re.MULTILINE)
                if match:
                    values.append(float(match.group(1)))
            if values:
                print(
                    f"  {name:<20} median {statistics.median(values):>10.2f}"
                    f"   range {min(values):.2f} - {max(values):.2f}"
                )
        if any("FAILED" in run for run in runs):
            print("  some runs FAILED")


if __name__ == "__main__":
    main()
