"""Markdown tables from codec_compare.py's output (tools/perf/media/README.md).

    python -I tools/perf/media/codec_report.py results.jsonl > codecs.md

Per sequence: every run, then for each FFmpeg codec the bit rate it needs to reach the engine's
VP8 top layer's SSIMULACRA2 (linear between its measured rates; blank outside them).
"""

import json
import sys


def interpolate(points, target, key_in, key_out):
    """`key_out` where `key_in` reaches `target`, linear between neighbouring points."""
    points = sorted(points, key=lambda point: point[key_in])
    for low, high in zip(points, points[1:]):
        if low[key_in] <= target <= high[key_in] and high[key_in] != low[key_in]:
            share = (target - low[key_in]) / (high[key_in] - low[key_in])
            return low[key_out] + share * (high[key_out] - low[key_out])
    return None


def number(value, digits=1):
    return "" if value is None else f"{value:.{digits}f}"


def main():
    runs = {}
    for line in open(sys.argv[1], encoding="utf-8"):
        record = json.loads(line)
        for result in record["results"]:
            runs.setdefault(record["sequence"], []).append({**result, "asked": record["asked_kbps"]})
    for sequence, results in runs.items():
        print(f"\n### {sequence}\n")
        print("| codec | asked kbit/s | sent kbit/s | PSNR-Y dB | SSIMULACRA2 | encode CPU ms/frame "
              "| decode CPU ms/frame (software) | decode CPU ms/frame (D3D11VA) |")
        print("|---|---|---|---|---|---|---|---|")
        for result in sorted(results, key=lambda result: (result["codec"], -result["asked"])):
            print(f"| {result['codec']} | {result['asked']} | {number(result['kbps'], 0)} "
                  f"| {number(result['psnr_y'], 2)} | {number(result['ssimulacra2'])} "
                  f"| {number(result.get('encode_cpu_ms'), 2)} "
                  f"| {number(result.get('decode_sw_cpu_ms') or result.get('decode_ms_p50'), 2)} "
                  f"| {number(result.get('decode_hw_cpu_ms'), 2)} |")
        reference = next((result for result in results if result["codec"] == "vp8-engine-top"), None)
        if reference is None:
            continue
        print(f"\nRate for VP8's SSIMULACRA2 ({reference['ssimulacra2']:.1f} at "
              f"{reference['kbps']:.0f} kbit/s):\n")
        print("| codec | kbit/s needed | against VP8 |")
        print("|---|---|---|")
        codecs = sorted({result["codec"] for result in results} - {"vp8-engine-top", "vp8-engine-simulcast"})
        for codec in codecs:
            points = [result for result in results if result["codec"] == codec and result["ssimulacra2"] is not None]
            needed = interpolate(points, reference["ssimulacra2"], "ssimulacra2", "kbps")
            change = "" if needed is None else f"{(needed / reference['kbps'] - 1) * 100:+.0f} %"
            lowest = min((point["ssimulacra2"] for point in points), default=None)
            note = "" if needed is not None else (
                "better even at its lowest rate" if lowest is not None and lowest > reference["ssimulacra2"]
                else "worse even at its highest rate")
            print(f"| {codec} | {number(needed, 0)} | {change or note} |")


if __name__ == "__main__":
    main()
