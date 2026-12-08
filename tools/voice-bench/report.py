"""Turns the bench's scores into the Markdown tables of docs/voice-quality-bench.md.

    uv run python -I report.py --data <dir>      # writes <dir>/report.md
"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path

import numpy as np

KBPS_SECONDS = 28.0  # every clip: 3 s lead, 24 s of speech, 1 s tail


def mean(values) -> float:
    values = [v for v in values if v is not None and not (isinstance(v, float) and math.isnan(v))]
    return float(np.mean(values)) if values else math.nan


def cell(value) -> str:
    if isinstance(value, float):
        if math.isnan(value):
            return "n/a"
        return f"{value:.2f}" if abs(value) < 100 else f"{value:.0f}"
    return str(value)


def table(header: list[str], rows: list[list]) -> str:
    lines = ["| " + " | ".join(header) + " |", "|" + "---|" * len(header)]
    lines += ["| " + " | ".join(cell(v) for v in row) + " |" for row in rows]
    return "\n".join(lines) + "\n"


def parts(entry: dict) -> tuple[str, str, str]:
    suite, condition, variant = entry["id"].split("/")
    return suite, condition, variant


def load(data: Path, suite: str) -> list[dict]:
    path = data / "scores" / f"{suite}.json"
    return [e for e in json.loads(path.read_text()) if "#" not in e["id"]] if path.exists() else []


def grouped(entries: list[dict], key) -> dict:
    groups: dict = {}
    for entry in entries:
        groups.setdefault(key(entry), []).append(entry)
    return groups


def summary(entries, variants, metrics, select=lambda c: True):
    rows = []
    by_variant = grouped([e for e in entries if select(parts(e)[1])], lambda e: parts(e)[2])
    for variant in variants:
        if variant in by_variant:
            rows.append([variant] + [mean(e.get(m) for e in by_variant[variant]) for m in metrics]
                        + [len(by_variant[variant])])
    return rows


DENOISE_ORDER = ["input", "product", "no_ns", "webrtc_moderate", "webrtc_high", "webrtc_veryhigh",
                 "rnnoise_agc_after", "dfn3", "dfn3_att30"]
DENOISE_METRICS = ["pesq_wb", "stoi", "si_sdr", "dnsmos_sig", "dnsmos_bak", "dnsmos_ovrl", "dnsmos_p808",
                   "residual_re_speech_db", "snr_gain_db", "onset_loss_db", "cut_onsets_pct", "offset_loss_db",
                   "gain_wobble_db", "clicks_per_min", "latency_ms"]


def denoise_section(data: Path) -> str:
    entries = load(data, "denoise")
    if not entries:
        return ""
    out = ["## Noise suppression (denoise suite)\n"]
    header = ["variant"] + DENOISE_METRICS + ["n"]
    out.append("### All noisy conditions (7 noises x 4 SNRs x 4 voices)\n")
    out.append(table(header, summary(entries, DENOISE_ORDER, DENOISE_METRICS, lambda c: "__clean" not in c)))
    out.append("\n### Clean speech (what each chain does to a voice with nothing to remove)\n")
    out.append(table(header, summary(entries, DENOISE_ORDER, DENOISE_METRICS, lambda c: "__clean" in c)))
    noises = ["fan", "keyboard", "mouse_click", "street", "children", "dog", "babble"]
    for metric in ["dnsmos_ovrl", "dnsmos_sig", "pesq_wb", "residual_re_speech_db", "onset_loss_db"]:
        out.append(f"\n### {metric} by noise (mean of 4 SNRs, 4 voices)\n")
        rows = []
        for variant in DENOISE_ORDER:
            row = [variant]
            for noise in noises:
                row.append(mean(e.get(metric) for e in entries
                                if parts(e)[2] == variant and parts(e)[1].split("__")[1:2] == [noise]))
            rows.append(row)
        out.append(table(["variant"] + noises, rows))
    for metric in ["dnsmos_ovrl", "pesq_wb"]:
        out.append(f"\n### {metric} by SNR (mean of 7 noises, 4 voices)\n")
        rows = []
        for variant in DENOISE_ORDER:
            row = [variant]
            for snr in ["20", "10", "5", "0"]:
                row.append(mean(e.get(metric) for e in entries
                                if parts(e)[2] == variant and parts(e)[1].endswith(f"__{snr}")))
            rows.append(row)
        out.append(table(["variant", "20 dB", "10 dB", "5 dB", "0 dB"], rows))
    out.append("\n### By voice (noisy conditions)\n")
    rows = []
    for variant in DENOISE_ORDER:
        row = [variant]
        for voice in ["en_male", "en_female", "fr_male", "fr_female"]:
            row.append(mean(e.get("dnsmos_ovrl") for e in entries if parts(e)[2] == variant
                            and parts(e)[1].startswith(voice + "__") and "__clean" not in parts(e)[1]))
        rows.append(row)
    out.append(table(["variant (DNSMOS OVRL)", "en_male", "en_female", "fr_male", "fr_female"], rows))
    return "\n".join(out)


def generic_section(data: Path, suite: str, title: str, order: list[str], metrics: list[str],
                    split_conditions: bool = False) -> str:
    entries = load(data, suite)
    if not entries:
        return ""
    out = [f"## {title}\n"]
    if split_conditions:
        conditions = sorted({parts(e)[1].split("__", 1)[1] for e in entries})
        for condition in conditions:
            out.append(f"\n### {condition}\n")
            out.append(table(["variant"] + metrics + ["n"],
                             summary(entries, order, metrics, lambda c, cond=condition: c.split("__", 1)[1] == cond)))
    else:
        out.append(table(["variant"] + metrics + ["n"], summary(entries, order, metrics)))
    return "\n".join(out)


def levels_section(data: Path) -> str:
    entries = load(data, "levels")
    if not entries:
        return ""
    out = ["## Automatic gain (levels suite: speech at -42, -36, -26, -16 dBFS over a -62 dBFS fan)\n"]
    order = ["input", "product", "rnnoise_agc_after", "agc_slow", "agc_slow_after", "agc_off", "streamer_enhancement",
             "rn_limit_10db", "rn_limit_10db_agc_max_gain_12db", "rn_limit_10db_fixed_6db_limiter",
             "rn_limit_10db_agc_off"]
    for metric in ["speech_dbfs", "gain_wobble_db", "residual_dbfs", "pesq_wb", "dnsmos_ovrl", "onset_loss_db"]:
        out.append(f"\n### {metric} by input level\n")
        rows = []
        for variant in order:
            row = [variant]
            for level in ["-42", "-36", "-26", "-16"]:
                row.append(mean(e.get(metric) for e in entries if parts(e)[2] == variant
                                and parts(e)[1].endswith(f"__{level}")))
            rows.append(row)
        out.append(table(["variant", "-42", "-36", "-26", "-16"], rows))
    spread = []
    for variant in order[1:]:
        levels = [mean(e.get("speech_dbfs") for e in entries if parts(e)[2] == variant
                       and parts(e)[1].endswith(f"__{level}")) for level in ["-42", "-36", "-26", "-16"]]
        spread.append([variant, max(levels) - min(levels)])
    out.append("\n### Output level spread for a 26 dB input spread (lower is steadier)\n")
    out.append(table(["variant", "spread dB"], spread))
    return "\n".join(out)


def codec_section(data: Path) -> str:
    entries = load(data, "codec")
    results = {e["id"]: e for e in json.loads((data / "results" / "codec.json").read_text())} \
        if (data / "results" / "codec.json").exists() else {}
    if not entries:
        return ""
    order = ["b24", "product", "b32_c10", "b32_fullband", "b40", "b48", "b48_fullband", "b64", "b64_audio", "b96",
             "b32_fec_off", "b32_loss20", "b32_dtx_off"]
    out = ["## Opus settings (codec suite: perfect network, scored against what was encoded)\n"]
    for condition in ["clean", "fan_20"]:
        rows = []
        for variant in order:
            chosen = [e for e in entries if parts(e)[2] == variant and parts(e)[1].endswith("__" + condition)]
            if not chosen:
                continue
            kbps = mean(results[e["id"]]["payload_bytes"] * 8 / KBPS_SECONDS / 1000 for e in chosen if e["id"] in results)
            rows.append([variant] + [mean(e.get(m) for e in chosen) for m in
                                     ["pesq_wb", "stoi", "dnsmos_sig", "dnsmos_ovrl", "dnsmos_p808", "hf_balance_db"]]
                        + [kbps, mean(results[e["id"]]["encoding_ns"]["mean"] / 1000 for e in chosen if e["id"] in results)])
        out.append(f"\n### {condition}\n")
        out.append(table(["variant", "PESQ-WB", "STOI", "SIG", "OVRL", "P.808", "HF balance dB", "kbit/s payload",
                          "encode us/20 ms"], rows))
    return "\n".join(out)


def network_section(data: Path) -> str:
    entries = load(data, "network")
    if not entries:
        return ""
    results = {e["id"]: e for e in json.loads((data / "results" / "network.json").read_text())}
    order = ["product", "deep_plc", "deep_plc_nolace", "b32_loss20_deep_plc", "b48_deep_plc", "b64_dred_deep_plc"]
    out = ["## Packet loss and jitter (network suite, scored against what was encoded)\n"]
    conditions = ["none_0", "random_5", "random_10", "random_20", "bursts_5", "bursts_10", "bursts_20"]
    for metric in ["pesq_wb", "dnsmos_ovrl", "dnsmos_sig", "clicks_per_min", "dropouts_per_min"]:
        for jitter in ["20", "60"]:
            out.append(f"\n### {metric}, jitter {jitter} ms\n")
            rows = []
            for variant in order:
                row = [variant]
                for condition in conditions:
                    row.append(mean(e.get(metric) for e in entries if parts(e)[2] == variant
                                    and parts(e)[1].split("__")[1] == condition
                                    and parts(e)[1].endswith(f"jitter_{jitter}")))
                rows.append(row)
            out.append(table(["variant"] + conditions, rows))
    out.append("\n### Latency (ms, sender to speaker, chain excluded) and recovery counts\n")
    rows = []
    for variant in order:
        for jitter in ["20", "60"]:
            chosen = [e for e in entries if parts(e)[2] == variant and parts(e)[1].endswith(f"jitter_{jitter}")]
            decisions = [results[e["id"]].get("decisions") for e in chosen if results.get(e["id"], {}).get("decisions")]
            rows.append([variant, jitter, mean(e.get("latency_ms") for e in chosen),
                         sum(d["dred"] for d in decisions) if decisions else "n/a",
                         sum(d["fec"] for d in decisions) if decisions else "n/a",
                         sum(d["concealed"] for d in decisions) if decisions else "n/a"])
    out.append(table(["variant", "jitter ms", "latency ms", "DRED frames", "FEC frames", "concealed"], rows))
    return "\n".join(out)


def extra_section(data: Path) -> str:
    path = data / "scores" / "extra.json"
    if not path.exists():
        return ""
    extra = json.loads(path.read_text())
    out = []
    if "echo_erle" in extra:
        out.append("## Echo cancellation: ERLE while only the far end talks\n")
        out.append(table(["job", "ERLE dB", "residual echo dBFS"],
                         [[r["id"], r["erle_db"], r["residual_echo_dbfs"]] for r in extra["echo_erle"]]))
    if "mix" in extra:
        out.append("\n## Mixing loud voices: limiters\n")
        out.append(table(["scene", "limiter", "samples over 0 dBFS before", "linear mix peak dBFS",
                          "distortion dB (re output)", "us per 10 ms"],
                         [[r["scene"], r["limiter"], r["overs_before_limiter"], r["ideal_peak_dbfs"],
                           r["distortion_db"], r["mixing_ns_median"] / 1000] for r in extra["mix"]]))
    if "resample" in extra:
        out.append("\n## Resampling (rubato, as the engine builds it)\n")
        out.append(table(["case", "tone Hz", "THD+N dB", "gain dB", "alias dB", "us per 10 ms"],
                         [[r["case"], r["frequency"], r.get("thd_n_db", math.nan), r.get("gain_db", math.nan),
                           r.get("alias_db", math.nan), r.get("us_per_10_ms") or math.nan] for r in extra["resample"]]))
    if "cpu" in extra:
        out.append("\n## CPU per 10 ms frame (one thread, release build)\n")
        rows = []
        for entry in extra["cpu"]:
            if entry["id"] == "info":
                out.append(f"libopus: {entry['opus_version']}, default complexity {entry['opus_default_complexity']}, "
                           f"lookahead {entry['opus_lookahead_samples']} samples\n")
                continue
            def stat(key, field):
                value = entry.get(key)
                return value[field] / 1000 if value else math.nan
            rows.append([entry["id"].split("/", 1)[1], stat("processing_ns", "mean"), stat("processing_ns", "p99"),
                         stat("encoding_ns", "mean") / 2, stat("receiving_ns", "mean"), stat("receiving_ns", "max")])
        out.append(table(["stage", "chain mean us", "chain p99 us", "encode mean us/10 ms", "receive mean us",
                          "receive max us"], rows))
    dfn = data / "results" / "dfn_timing.jsonl"
    if dfn.exists():
        lines = [json.loads(line) for line in dfn.read_text().splitlines() if line.strip()]
        out.append(f"\nDeepFilterNet 3 (tract, parallel runs, {len(lines)} files): median "
                   f"{mean(l['median_ns'] for l in lines) / 1000:.0f} us, p99 {mean(l['p99_ns'] for l in lines) / 1000:.0f} us "
                   f"per 10 ms hop; model load {mean(l['load_s'] for l in lines):.2f} s; algorithmic delay "
                   f"{lines[0]['delay_samples'] / 48:.1f} ms.\n")
    return "\n".join(out)


FIDELITY_PRIMARY = [("coherent_sdr", 1), ("pesq_wb", 1), ("stoi", 1), ("cut_segments_pct", -1)]
FIDELITY_COLUMNS = ["coherent_sdr", "block_si_sdr", "pesq_wb", "stoi", "cut_segments_pct", "lost_speech_db", "onset_loss_db",
                    "spectral_deviation_db", "octave_125", "octave_8000", "residual_re_speech_db", "hiss_dbfs",
                    "clicks_per_min", "pops_per_min", "dnsmos_ovrl", "latency_ms"]


def fidelity_ranking(entries: list[dict], select=lambda condition: True) -> list[list]:
    """Variants sorted by a fidelity index: the mean, over coherent SDR, PESQ-WB, STOI and
    the share of cut speech, of each variant's rank among the variants (1 is best, 0 worst)."""
    by_variant = grouped([e for e in entries if select(parts(e)[1])], lambda e: parts(e)[2])
    means = {variant: {key: mean(e.get(key) for e in group) for key in FIDELITY_COLUMNS}
             for variant, group in by_variant.items()}
    names = list(means)
    index = {name: 0.0 for name in names}
    for key, sign in FIDELITY_PRIMARY:
        values = sorted(names, key=lambda name: sign * means[name][key])
        for position, name in enumerate(values):
            index[name] += position / max(1, len(values) - 1) / len(FIDELITY_PRIMARY)
    ordered = sorted(names, key=lambda name: -index[name])
    return [[name, index[name]] + [means[name][key] for key in FIDELITY_COLUMNS] + [len(by_variant[name])]
            for name in ordered]


def fidelity_section(data: Path, suite: str, title: str) -> str:
    entries = load(data, suite)
    if not entries:
        return ""
    header = ["variant", "fidelity index"] + FIDELITY_COLUMNS + ["n"]
    out = [f"## {title}\n", "### All conditions (clean and 7 noises at 20, 10, 5 dB, 4 voices)\n",
           table(header, fidelity_ranking(entries)),
           "\n### Clean voice only\n", table(header, fidelity_ranking(entries, lambda c: c.endswith("__clean")))]
    for snr in ["20", "10", "5"]:
        out.append(f"\n### {snr} dB SNR only\n")
        out.append(table(header, fidelity_ranking(entries, lambda c, snr=snr: c.endswith(f"__{snr}"))))
    noises = ["fan", "keyboard", "mouse_click", "street", "children", "dog", "babble"]
    for metric in ["pesq_wb", "cut_segments_pct", "residual_re_speech_db"]:
        out.append(f"\n### {metric} by noise\n")
        rows = []
        for variant in sorted({parts(e)[2] for e in entries}):
            rows.append([variant] + [mean(e.get(metric) for e in entries if parts(e)[2] == variant
                                          and parts(e)[1].split("__")[1:2] == [noise]) for noise in noises])
        out.append(table(["variant"] + noises, rows))
    out.append("\n### Octave bands of the voice, output against reference (dB, 250 Hz to 4 kHz mean removed)\n")
    rows = []
    for variant in sorted({parts(e)[2] for e in entries}):
        rows.append([variant] + [mean(e.get(f"octave_{c}") for e in entries if parts(e)[2] == variant)
                                 for c in [63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]])
    out.append(table(["variant", "63", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"], rows))
    return "\n".join(out)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--data", type=Path, required=True)
    data = parser.parse_args().data
    sections = [
        denoise_section(data),
        levels_section(data),
        generic_section(data, "gate", "Gate (gate suite)",
                        ["input", "automatic", "automatic_opus_dtx", "threshold_50", "threshold_40", "smooth_50",
                         "smooth_50_lookahead", "smooth_40_lookahead"],
                        ["onset_loss_db", "cut_onsets_pct", "offset_loss_db", "cut_offsets_pct", "residual_dbfs",
                         "clicks_per_min", "pesq_wb", "dnsmos_ovrl", "latency_ms"], split_conditions=True),
        generic_section(data, "echo", "Echo cancellation: double talk (near end against its clean reference)",
                        ["input", "product", "aec_off", "delay_hint_0", "delay_hint_150", "webrtc_moderate"],
                        ["pesq_wb", "stoi", "dnsmos_sig", "dnsmos_bak", "dnsmos_ovrl", "onset_loss_db"]),
        generic_section(data, "reverb", "Room reverberation (RT60 0.6 s, fan at 25 dB SNR; reference: dry voice)",
                        ["input", "product", "no_ns", "webrtc_moderate", "dfn3", "dfn3_att30"],
                        ["dnsmos_sig", "dnsmos_bak", "dnsmos_ovrl", "dnsmos_p808", "pesq_wb", "stoi", "residual_dbfs"]),
        codec_section(data),
        network_section(data),
        generic_section(data, "drift", "Clock drift (sender 300 ppm fast or slow)", ["product", "deep_plc"],
                        ["pesq_wb", "dnsmos_ovrl", "clicks_per_min", "dropouts_per_min", "latency_ms"],
                        split_conditions=True),
        extra_section(data),
        fidelity_section(data, "fidelity", "Iteration 2, stage A: suppressors, fidelity first"),
        fidelity_section(data, "fidelity_b", "Iteration 2, stage B: around the best chain"),
        fidelity_section(data, "fidelity_c", "Iteration 2, stage C: the recommended chain"),
    ]
    (data / "report.md").write_text("\n\n".join(s for s in sections if s), encoding="utf-8")
    print(data / "report.md")


if __name__ == "__main__":
    main()
