"""Mellow's offline voice bench: builds the test conditions, runs them through the desktop's own
voice chain (`crates/mellow-media/examples/voice_bench.rs`, feature `voice-lab`), scores them and
writes the tables (`report.md`) and the listening page (`listen/index.html`).

    uv run python -I corpus.py --data <dir>
    uv run python -I bench.py --data <dir> --bench <path to voice_bench(.exe)> [--dfn <path>]

See docs/voice-quality-bench.md for the method and the results.
"""

from __future__ import annotations

import argparse
import json
import math
import multiprocessing
import os
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np
import soundfile

# Run with `python -I` (data directories are untrusted): only this script's own folder is added.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import metrics  # noqa: E402

RATE = 48_000
LEAD_SECONDS = 3.0
TAIL_SECONDS = 1.0
SPEECH_LEVEL = -26.0
VOICES = ["en_male", "en_female", "fr_male", "fr_female"]
NOISES = ["fan", "keyboard", "mouse_click", "street", "children", "dog", "babble"]
SNRS = [20, 10, 5, 0]
STREAMER = [3.0, -3.0, 4.0]

# Chain variants (JSON for the Rust runner; a missing field keeps the desktop's value).
CHAINS: dict[str, dict] = {
    "product": {},
    "no_ns": {"denoiser": "off"},
    "webrtc_moderate": {"denoiser": "webrtc-moderate"},
    "webrtc_high": {"denoiser": "webrtc-high"},
    "webrtc_veryhigh": {"denoiser": "webrtc-veryhigh"},
    "rnnoise_agc_after": {"agc_after_denoiser": True},
    # DeepFilterNet 3 runs first (outside the chain), then the chain without its own denoiser.
    "dfn3": {"denoiser": "off", "dfn": 100},
    "dfn3_att30": {"denoiser": "off", "dfn": 30},
}


@dataclass
class Job:
    suite: str
    condition: str
    variant: str
    microphone: Path
    reference: Path
    variant_json: dict
    noisy: Path | None = None
    far_end: Path | None = None
    playback_delay_ms: int = 40
    dfn: float | None = None
    score_against_processed: bool = False
    span: tuple[int, int] | None = None
    extra: dict = field(default_factory=dict)

    @property
    def id(self) -> str:
        return f"{self.suite}/{self.condition}/{self.variant}"


# ------------------------------------------------------------------------------------------------
# Signals
# ------------------------------------------------------------------------------------------------

def read_wav(path: Path) -> np.ndarray:
    samples, rate = soundfile.read(path, dtype="float64")
    assert rate == RATE, f"{path} is {rate} Hz"
    return samples


def write_f32(path: Path, samples: np.ndarray) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    samples.astype("<f4").tofile(path)
    return path


def read_f32(path: Path) -> np.ndarray:
    return np.fromfile(path, dtype="<f4").astype(np.float64)


def at_level(signal: np.ndarray, level: float) -> np.ndarray:
    return signal * 10 ** ((level - metrics.active_level(signal)) / 20)


def placed(speech: np.ndarray, lead: float = LEAD_SECONDS, tail: float = TAIL_SECONDS) -> np.ndarray:
    return np.concatenate([np.zeros(int(lead * RATE)), speech, np.zeros(int(tail * RATE))])


def noise_segment(noise: np.ndarray, length: int, offset_seconds: float) -> np.ndarray:
    start = int(offset_seconds * RATE) % max(1, noise.size - 1)
    tiled = np.tile(noise, 2 + length // noise.size)
    return tiled[start: start + length]


def room_impulse_response(rt60: float, seed: int) -> np.ndarray:
    """A synthetic room: the direct path, sparse early reflections, then exponentially decaying
    noise (RT60), low-passed as air and walls do. Deterministic."""
    random = np.random.default_rng(seed)
    length = int(rt60 * 1.2 * RATE)
    time = np.arange(length) / RATE
    tail = random.standard_normal(length) * np.exp(-6.91 * time / rt60) * 0.08
    tail[: int(0.004 * RATE)] = 0
    for _ in range(8):
        tail[int(random.uniform(0.003, 0.03) * RATE)] += random.uniform(-0.5, 0.5)
    tail = np.convolve(tail, np.hanning(9) / np.hanning(9).sum(), mode="same")
    tail[0] = 1.0
    return tail


def clipped(signal: np.ndarray) -> np.ndarray:
    """What a microphone's converter does to peaks over full scale."""
    return np.clip(signal, -1.0, 1.0)


class Signals:
    def __init__(self, data: Path) -> None:
        self.sources = data / "sources"
        self.root = data / "signals"
        self.cache: dict[str, np.ndarray] = {}

    def source(self, name: str) -> np.ndarray:
        if name not in self.cache:
            self.cache[name] = read_wav(self.sources / f"{name}.wav")
        return self.cache[name]

    def file(self, name: str, build) -> Path:
        path = self.root / f"{name}.f32"
        if not path.exists():
            write_f32(path, build())
        return path

    def clean(self, voice: str, level: float = SPEECH_LEVEL) -> Path:
        return self.file(f"clean_{voice}_{level:g}", lambda: placed(at_level(self.source(voice), level)))

    def noisy(self, voice: str, noise: str, snr: float, level: float = SPEECH_LEVEL) -> Path:
        def build() -> np.ndarray:
            clean = read_f32(self.clean(voice, level))
            speech_power = 10 ** (metrics.active_level(clean) / 10)
            segment = noise_segment(self.source(noise), clean.size, VOICES.index(voice) * 3.7)
            segment *= math.sqrt(speech_power / 10 ** (snr / 10) / max(np.mean(segment ** 2), 1e-20))
            return clipped(clean + segment)
        return self.file(f"noisy_{voice}_{noise}_{snr:g}_{level:g}", build)

    def with_floor(self, voice: str, noise: str, floor_dbfs: float, level: float) -> Path:
        """Speech at `level` over a noise at a fixed absolute level (a room's floor)."""
        def build() -> np.ndarray:
            clean = read_f32(self.clean(voice, level))
            segment = noise_segment(self.source(noise), clean.size, VOICES.index(voice) * 3.7)
            segment *= 10 ** (floor_dbfs / 20) / math.sqrt(max(np.mean(segment ** 2), 1e-20))
            return clipped(clean + segment)
        return self.file(f"floor_{voice}_{noise}_{floor_dbfs:g}_{level:g}", build)

    def reverberant(self, voice: str) -> Path:
        def build() -> np.ndarray:
            dry = self.source(voice)
            wet = np.convolve(dry, room_impulse_response(0.6, seed=VOICES.index(voice)))[: dry.size]
            wet = placed(at_level(wet, SPEECH_LEVEL))
            segment = noise_segment(self.source("fan"), wet.size, 1.0)
            segment *= 10 ** ((SPEECH_LEVEL - 25) / 20) / math.sqrt(np.mean(segment ** 2))
            return clipped(wet + segment)
        return self.file(f"reverb_{voice}", build)

    def echo_scene(self, near: str, far: str) -> tuple[Path, Path, Path]:
        """Far end alone for 12 s, then both talk for 12 s: (microphone, far end, near reference)."""
        total = int((LEAD_SECONDS + 24 + TAIL_SECONDS) * RATE)
        far_signal = np.zeros(total)
        far_speech = at_level(self.source(far), SPEECH_LEVEL)
        far_signal[int(LEAD_SECONDS * RATE): int(LEAD_SECONDS * RATE) + far_speech.size] = far_speech
        near_signal = np.zeros(total)
        near_speech = at_level(self.source(near), SPEECH_LEVEL)[: 12 * RATE]
        start = int((LEAD_SECONDS + 12) * RATE)
        near_signal[start: start + near_speech.size] = near_speech
        # The speakers' path: 30 ms of device latency, a little speaker distortion, the room.
        speaker = np.tanh(1.5 * far_signal) / 1.5
        echo = np.convolve(speaker, room_impulse_response(0.3, seed=42))[:total]
        echo = np.concatenate([np.zeros(int(0.03 * RATE)), echo])[:total]
        echo *= 10 ** ((SPEECH_LEVEL - 6 - metrics.active_level(echo)) / 20)
        floor = noise_segment(self.source("fan"), total, 2.0)
        floor *= 10 ** (-65 / 20) / math.sqrt(np.mean(floor ** 2))
        name = f"echo_{near}_{far}"
        return (self.file(f"{name}_mic", lambda: clipped(near_signal + echo + floor)),
                self.file(f"{name}_far", lambda: far_signal),
                self.file(f"{name}_near", lambda: near_signal))


# ------------------------------------------------------------------------------------------------
# Suites
# ------------------------------------------------------------------------------------------------

def chain_job(suite: str, condition: str, variant: str, microphone: Path, reference: Path,
              noisy: Path | None = None, gate: dict | None = None, **extra) -> Job:
    chain = dict(CHAINS[variant]) if variant in CHAINS else {}
    dfn = chain.pop("dfn", None)
    return Job(suite, condition, variant, microphone, reference,
               {"chain": chain, "gate": gate or {"mode": "automatic"}, "codec": None},
               noisy=noisy or microphone, dfn=dfn, **extra)


def denoise_suite(signals: Signals, variants: list[str]) -> list[Job]:
    jobs = []
    for voice in VOICES:
        clean = signals.clean(voice)
        jobs += [chain_job("denoise", f"{voice}__clean", variant, clean, clean) for variant in variants]
        for noise in NOISES:
            for snr in SNRS:
                noisy = signals.noisy(voice, noise, snr)
                jobs += [chain_job("denoise", f"{voice}__{noise}__{snr}", variant, noisy, clean)
                         for variant in variants]
    return jobs


LEVEL_VARIANTS: dict[str, dict] = {
    "product": {},
    "rnnoise_agc_after": {"agc_after_denoiser": True},
    "agc_slow": {"agc": {"max_change_db_per_s": 3.0}},
    "agc_slow_after": {"agc": {"max_change_db_per_s": 3.0}, "agc_after_denoiser": True},
    "agc_off": {"agc": False},
    "streamer_enhancement": {"enhancement": STREAMER},
    "rn_limit_10db": {"agc_after_denoiser": True, "shaping": {"dry": 0.316}},
    "rn_limit_10db_agc_max_gain_12db": {"agc_after_denoiser": True, "shaping": {"dry": 0.316},
                                        "agc": {"max_gain_db": 12, "initial_gain_db": 6}},
    "rn_limit_10db_fixed_6db_limiter": {"agc_after_denoiser": True, "shaping": {"dry": 0.316}, "agc": False,
                                        "post": {"fixed_gain_db": 6}},
    "rn_limit_10db_agc_off": {"agc_after_denoiser": True, "shaping": {"dry": 0.316}, "agc": False},
}


def levels_suite(signals: Signals) -> list[Job]:
    jobs = []
    for voice in VOICES:
        for level in [-42, -36, -26, -16]:
            microphone = signals.with_floor(voice, "fan", -62, level)
            clean = signals.clean(voice, level)
            for variant, chain in LEVEL_VARIANTS.items():
                jobs.append(Job("levels", f"{voice}__{level}", variant, microphone, clean,
                                {"chain": chain, "gate": {"mode": "automatic"}, "codec": None}, noisy=microphone))
    return jobs


GATES: dict[str, dict] = {
    "automatic": {"mode": "automatic"},
    "threshold_50": {"mode": "threshold", "threshold_db": -50},
    "threshold_40": {"mode": "threshold", "threshold_db": -40},
    "smooth_50": {"mode": "smooth", "threshold_db": -50, "hold_ms": 300, "fade_in_ms": 5, "fade_out_ms": 60},
    "smooth_50_lookahead": {"mode": "smooth", "threshold_db": -50, "hold_ms": 300, "fade_in_ms": 5,
                            "fade_out_ms": 60, "lookahead_frames": 2},
    "smooth_40_lookahead": {"mode": "smooth", "threshold_db": -40, "hold_ms": 300, "fade_in_ms": 5,
                            "fade_out_ms": 60, "lookahead_frames": 2},
}


def gate_suite(signals: Signals) -> list[Job]:
    jobs = []
    for voice in VOICES:
        clean = signals.clean(voice)
        for condition, microphone in [("floor", signals.with_floor(voice, "fan", -65, SPEECH_LEVEL)),
                                      ("keyboard_15", signals.noisy(voice, "keyboard", 15)),
                                      ("fan_15", signals.noisy(voice, "fan", 15))]:
            for variant, gate in GATES.items():
                jobs.append(Job("gate", f"{voice}__{condition}", variant, microphone, clean,
                                {"chain": {}, "gate": gate, "codec": None}, noisy=microphone))
            # Opus's own DTX after the default (no gate): does it cut words?
            jobs.append(Job("gate", f"{voice}__{condition}", "automatic_opus_dtx", microphone, clean,
                            {"chain": {}, "gate": GATES["automatic"], "codec": {}}, noisy=microphone))
    return jobs


def echo_suite(signals: Signals) -> list[Job]:
    jobs = []
    for near, far in [("fr_female", "en_male"), ("en_female", "fr_male")]:
        microphone, far_end, near_reference = signals.echo_scene(near, far)
        variants = {
            "product": ({}, 40),
            "aec_off": ({"aec": False}, 40),
            "delay_hint_0": ({}, 0),
            "delay_hint_150": ({}, 150),
            "webrtc_moderate": ({"denoiser": "webrtc-moderate"}, 40),
        }
        for variant, (chain, delay) in variants.items():
            jobs.append(Job("echo", f"{near}__{far}", variant, microphone, near_reference,
                            {"chain": chain, "gate": {"mode": "automatic"}, "codec": None},
                            noisy=microphone, far_end=far_end, playback_delay_ms=delay))
    return jobs


def reverb_suite(signals: Signals) -> list[Job]:
    jobs = []
    for voice in VOICES:
        microphone = signals.reverberant(voice)
        clean = signals.clean(voice)
        jobs += [chain_job("reverb", voice, variant, microphone, clean)
                 for variant in ["product", "no_ns", "webrtc_moderate", "dfn3", "dfn3_att30"]]
    return jobs


CODECS: dict[str, dict] = {
    "b24": {"bitrate": 24_000},
    "product": {},
    "b40": {"bitrate": 40_000},
    "b48": {"bitrate": 48_000},
    "b64": {"bitrate": 64_000},
    "b96": {"bitrate": 96_000},
    "b32_c10": {"complexity": 10},
    "b32_fullband": {"bandwidth": "fullband"},
    "b48_fullband": {"bitrate": 48_000, "bandwidth": "fullband"},
    "b64_audio": {"bitrate": 64_000, "application": "audio"},
    "b32_fec_off": {"fec": False},
    "b32_loss20": {"loss_percent": 20},
    "b32_dtx_off": {"dtx": False},
}


def codec_suite(signals: Signals) -> list[Job]:
    jobs = []
    for voice in VOICES:
        clean = signals.clean(voice)
        for condition, microphone in [("clean", clean), ("fan_20", signals.noisy(voice, "fan", 20))]:
            for variant, codec in CODECS.items():
                jobs.append(Job("codec", f"{voice}__{condition}", variant, microphone, clean,
                                {"chain": {}, "gate": {"mode": "automatic"}, "codec": codec},
                                noisy=microphone, score_against_processed=True))
    return jobs


NETWORK_VARIANTS: dict[str, dict] = {
    "product": {},
    "deep_plc": {"decoder_complexity": 5},
    "deep_plc_nolace": {"decoder_complexity": 7},
    "b32_loss20_deep_plc": {"loss_percent": 20, "decoder_complexity": 5},
    "b48_deep_plc": {"bitrate": 48_000, "decoder_complexity": 5},
    "b64_dred_deep_plc": {"bitrate": 64_000, "dred_frames": 50, "dred": True, "decoder_complexity": 5},
}
LOSSES = [("none", 0.0), ("random", 0.05), ("random", 0.10), ("random", 0.20),
          ("bursts", 0.05), ("bursts", 0.10), ("bursts", 0.20)]


def network_suite(signals: Signals) -> list[Job]:
    jobs = []
    for voice in VOICES:
        clean = signals.clean(voice)
        for model, loss in LOSSES:
            for jitter in [20, 60]:
                condition = f"{voice}__{model}_{int(loss * 100)}__jitter_{jitter}"
                network = {"loss": model, "loss_fraction": loss, "mean_burst": 3, "jitter_ms": jitter,
                           "seed": VOICES.index(voice) * 100 + jitter}
                for variant, codec in NETWORK_VARIANTS.items():
                    jobs.append(Job("network", condition, variant, clean, clean,
                                    {"chain": {}, "gate": {"mode": "automatic"},
                                     "codec": {**codec, "network": network}},
                                    score_against_processed=True))
    return jobs


def drift_suite(signals: Signals) -> list[Job]:
    jobs = []
    for voice in VOICES:
        clean = signals.clean(voice)
        for ppm in [-300, 300]:
            for jitter in [5, 40]:
                network = {"jitter_ms": jitter, "sender_ppm": ppm, "seed": 7}
                for variant, codec in [("product", {}), ("deep_plc", {"decoder_complexity": 5})]:
                    jobs.append(Job("drift", f"{voice}__ppm_{ppm}__jitter_{jitter}", variant, clean, clean,
                                    {"chain": {}, "gate": {"mode": "automatic"},
                                     "codec": {**codec, "network": network}},
                                    score_against_processed=True))
    return jobs


DISSECT: dict[str, dict] = {
    "hpf_only": {"aec": False, "denoiser": "off", "agc": False},
    "hpf_aec": {"denoiser": "off", "agc": False},
    "hpf_agc": {"aec": False, "denoiser": "off"},
    "hpf_rnnoise": {"aec": False, "agc": False},
    "hpf_aec_rnnoise": {"agc": False},
    "product": {},
}


def dissect_suite(signals: Signals) -> list[Job]:
    """Each stage of the desktop's chain alone, on clean speech and on fan noise at 10 dB."""
    jobs = []
    for voice in VOICES:
        clean = signals.clean(voice)
        for condition, microphone in [("clean", clean), ("fan_10", signals.noisy(voice, "fan", 10))]:
            for variant, chain in DISSECT.items():
                jobs.append(Job("dissect", f"{voice}__{condition}", variant, microphone, clean,
                                {"chain": chain, "gate": {"mode": "automatic"}, "codec": None}, noisy=microphone))
    return jobs


# Iteration 2 (fidelity first): every chain runs the gain after RNNoise unless it says otherwise,
# as the desktop branch feat/voice-quality now does.
AFTER = {"agc_after_denoiser": True}
FIDELITY: dict[str, dict] = {
    "product": {"chain": {}},
    "agc_after": {"chain": AFTER},
    "no_ns": {"chain": {"denoiser": "off"}},
    "webrtc_low": {"chain": {"denoiser": "webrtc-low"}},
    "rn_wet70_3db": {"chain": {**AFTER, "shaping": {"dry": 0.7}}},
    "rn_limit_6db": {"chain": {**AFTER, "shaping": {"dry": 0.5}}},
    "rn_limit_10db": {"chain": {**AFTER, "shaping": {"dry": 0.316}}},
    "rn_limit_15db": {"chain": {**AFTER, "shaping": {"dry": 0.178}}},
    "rn_limit_20db": {"chain": {**AFTER, "shaping": {"dry": 0.1}}},
    "rn_band_floor_10db": {"chain": {**AFTER, "shaping": {"floor_db": -10}}},
    "rn_band_floor_15db": {"chain": {**AFTER, "shaping": {"floor_db": -15}}},
    "rn_smooth_floor_15db": {"chain": {**AFTER, "shaping": {"floor_db": -15, "release_ms": 80}}},
    "rn_smooth_lookahead_floor_10db": {"chain": {**AFTER, "shaping": {"floor_db": -10, "release_ms": 80,
                                                                       "lookahead": 2}}},
    "rn_smooth_lookahead_floor_15db": {"chain": {**AFTER, "shaping": {"floor_db": -15, "release_ms": 80,
                                                                       "lookahead": 2}}},
    "rn_smooth_lookahead_floor_20db": {"chain": {**AFTER, "shaping": {"floor_db": -20, "release_ms": 80,
                                                                       "lookahead": 2}}},
    "dfn_limit_6db": {"chain": {"denoiser": "off"}, "dfn": 6},
    "dfn_limit_10db": {"chain": {"denoiser": "off"}, "dfn": 10},
    "dfn_limit_15db": {"chain": {"denoiser": "off"}, "dfn": 15},
    "dfn_limit_20db": {"chain": {"denoiser": "off"}, "dfn": 20},
    "dfn_full": {"chain": {"denoiser": "off"}, "dfn": 100},
}
FIDELITY_SNRS = [20, 10, 5]
# Stage B: around the best chain of stage A (set once stage A is read; see the doc).
# Stage A's winner (fidelity first, then residual noise and cost): RNNoise limited to 10 dB.
BEST: dict = {**AFTER, "shaping": {"dry": 0.316}}
DE_ESSER = [-10, 6]


def stage_b(best: dict) -> dict[str, dict]:
    """Gain, tone, gate and Opus around `best` (a chain JSON)."""
    without_after = {key: value for key, value in best.items() if key != "agc_after_denoiser"}
    perfect = {"network": {"loss": "none"}}
    return {
        "best": {"chain": best},
        "best_agc_before": {"chain": without_after},
        "best_agc_off": {"chain": {**best, "agc": False}},
        "best_agc_slow": {"chain": {**best, "agc": {"max_change_db_per_s": 3.0}}},
        "best_agc_max_gain_12db": {"chain": {**best, "agc": {"max_gain_db": 12, "initial_gain_db": 6}}},
        "best_limiter_only": {"chain": {**best, "agc": False, "post": {"fixed_gain_db": 0}}},
        "best_fixed_gain_6db_limiter": {"chain": {**best, "agc": False, "post": {"fixed_gain_db": 6}}},
        "best_high_pass_90": {"chain": {**best, "post": {"high_pass_hz": 90}}},
        "best_de_esser": {"chain": {**best, "post": {"de_esser": DE_ESSER}}},
        "best_high_pass_90_de_esser": {"chain": {**best, "post": {"high_pass_hz": 90, "de_esser": DE_ESSER}}},
        "best_gate_50": {"chain": best, "gate": {"mode": "threshold", "threshold_db": -50}},
        "best_gate_50_fades": {"chain": best, "gate": {"mode": "smooth", "threshold_db": -50, "hold_ms": 300,
                                                         "fade_in_ms": 5, "fade_out_ms": 60}},
        "best_opus_32": {"chain": best, "codec": {**perfect}},
        "best_opus_32_dtx_off": {"chain": best, "codec": {"dtx": False, **perfect}},
        "best_opus_48": {"chain": best, "codec": {"bitrate": 48_000, **perfect}},
        "best_opus_48_dtx_off": {"chain": best, "codec": {"bitrate": 48_000, "dtx": False, **perfect}},
        "best_opus_64": {"chain": best, "codec": {"bitrate": 64_000, **perfect}},
        "best_opus_64_dtx_off": {"chain": best, "codec": {"bitrate": 64_000, "dtx": False, **perfect}},
        "product_opus_32": {"chain": {}, "codec": {**perfect}},
    }


FIDELITY_B: dict[str, dict] = stage_b(BEST)

# Stage C: stage B's winner (AGC2 capped at 12 dB of gain), WebRTC's processing at 48 kHz, the
# codec on it, and a stronger option.
RECOMMENDED: dict = {**BEST, "agc": {"max_gain_db": 12, "initial_gain_db": 6}}
STRONGER: dict = {**AFTER, "shaping": {"dry": 0.178}, "agc": {"max_gain_db": 12, "initial_gain_db": 6}}
OPUS_48_NO_DTX = {"bitrate": 48_000, "dtx": False, "network": {"loss": "none"}}
FIDELITY_C: dict[str, dict] = {
    "recommended": {"chain": RECOMMENDED},
    "recommended_48k": {"chain": {**RECOMMENDED, "rate_48k": True}},
    "recommended_48k_opus_48_dtx_off": {"chain": {**RECOMMENDED, "rate_48k": True}, "codec": OPUS_48_NO_DTX},
    "recommended_opus_48_dtx_off": {"chain": RECOMMENDED, "codec": OPUS_48_NO_DTX},
    "recommended_opus_64_dtx_off": {"chain": RECOMMENDED,
                                    "codec": {**OPUS_48_NO_DTX, "bitrate": 64_000}},
    "recommended_opus_32_dtx_on": {"chain": RECOMMENDED, "codec": {"network": {"loss": "none"}}},
    "stronger_15db": {"chain": STRONGER},
    "stronger_15db_48k": {"chain": {**STRONGER, "rate_48k": True}},
    "stronger_15db_opus_48_dtx_off": {"chain": STRONGER, "codec": OPUS_48_NO_DTX},
    "product": {"chain": {}},
    "product_opus_32": {"chain": {}, "codec": {"network": {"loss": "none"}}},
}


def fidelity_jobs(signals: Signals, suite: str, variants: dict[str, dict]) -> list[Job]:
    jobs = []
    for voice in VOICES:
        clean = signals.clean(voice)
        scenes = [(f"{voice}__clean", clean)] + [
            (f"{voice}__{noise}__{snr}", signals.noisy(voice, noise, snr))
            for noise in NOISES for snr in FIDELITY_SNRS]
        for condition, microphone in scenes:
            for variant, spec in variants.items():
                jobs.append(Job(suite, condition, variant, microphone, clean,
                                {"chain": spec["chain"], "gate": spec.get("gate", {"mode": "automatic"}),
                                 "codec": spec.get("codec")},
                                noisy=microphone, dfn=spec.get("dfn")))
    return jobs


def run_suite(jobs: list[Job], data: Path, bench: Path, dfn: Path | None, threads: int) -> None:
    outputs = data / "outputs"
    rust_jobs = []
    dfn_pairs: dict[float, list[tuple[Path, Path]]] = {}
    for job in jobs:
        processed = outputs / f"{job.id}.processed.f32"
        received = outputs / f"{job.id}.received.f32"
        processed.parent.mkdir(parents=True, exist_ok=True)
        microphone = job.microphone
        if job.dfn is not None:
            if dfn is None:
                continue
            microphone = data / "dfn" / f"{job.microphone.stem}__att{job.dfn:g}.f32"
            microphone.parent.mkdir(parents=True, exist_ok=True)
            if not microphone.exists():
                dfn_pairs.setdefault(job.dfn, [])
                if (job.microphone, microphone) not in dfn_pairs[job.dfn]:
                    dfn_pairs[job.dfn].append((job.microphone, microphone))
        if processed.exists() and (job.variant_json["codec"] is None or received.exists()):
            continue
        rust_jobs.append({
            "kind": "pipeline", "id": job.id, "microphone": str(microphone),
            "far_end": str(job.far_end) if job.far_end else None, "playback_delay_ms": job.playback_delay_ms,
            "variant": job.variant_json, "output_processed": str(processed),
            "output_received": str(received) if job.variant_json["codec"] is not None else None,
        })
    for attenuation, pairs in dfn_pairs.items():
        run_dfn(dfn, attenuation, pairs, data, threads)
    if rust_jobs:
        run_rust(bench, rust_jobs, data / "results" / f"{jobs[0].suite}.json", threads)


def run_dfn(dfn: Path, attenuation: float, pairs: list[tuple[Path, Path]], data: Path, threads: int) -> None:
    chunks = [pairs[index::threads] for index in range(threads)]
    processes = []
    for chunk in chunks:
        if not chunk:
            continue
        arguments = [str(dfn), str(attenuation)] + [str(path) for pair in chunk for path in pair]
        processes.append(subprocess.Popen(arguments, stdout=subprocess.PIPE, text=True))
    log = data / "results" / "dfn_timing.jsonl"
    log.parent.mkdir(parents=True, exist_ok=True)
    with log.open("a") as handle:
        for process in processes:
            out, _ = process.communicate()
            if process.returncode != 0:
                raise SystemExit("DeepFilterNet failed")
            handle.write(out)


def run_rust(bench: Path, rust_jobs: list[dict], results: Path, threads: int) -> None:
    results.parent.mkdir(parents=True, exist_ok=True)
    jobs_file = results.with_suffix(".jobs.json")
    jobs_file.write_text(json.dumps({"threads": threads, "jobs": rust_jobs}))
    partial = results.with_suffix(".partial.json")
    subprocess.run([str(bench), str(jobs_file), str(partial)], check=True)
    merged = {entry["id"]: entry for entry in json.loads(results.read_text())} if results.exists() else {}
    merged.update({entry["id"]: entry for entry in json.loads(partial.read_text())})
    results.write_text(json.dumps(list(merged.values()), indent=1))
    partial.unlink()


def latency_key(job: Job) -> str:
    return json.dumps({"chain": job.variant_json["chain"], "gate": job.variant_json["gate"], "dfn": job.dfn},
                      sort_keys=True)


def measure_latencies(jobs: list[Job], signals: Signals, data: Path, bench: Path, dfn: Path | None) -> dict[str, int]:
    """Each chain's fixed latency, from clean speech through it (correlation is unreliable on
    reverberant or echoing inputs, so chain-only suites use these)."""
    path = data / "scores" / "latency.json"
    known = json.loads(path.read_text()) if path.exists() else {}
    clean = signals.clean("en_male")
    missing = {}
    for job in jobs:
        if job.variant_json["codec"] is None and latency_key(job) not in known:
            missing[latency_key(job)] = job
    if missing:
        probes = []
        for index, (key, job) in enumerate(missing.items()):
            probes.append(Job("latency", "clean_en_male", f"probe{len(known) + index}", clean, clean,
                              {**job.variant_json, "gate": {"mode": "automatic"}}
                              if job.variant_json["gate"].get("mode") == "threshold" else job.variant_json,
                              dfn=job.dfn))
        run_suite(probes, data, bench, dfn, 8)
        reference = read_f32(clean)
        for (key, _), probe in zip(missing.items(), probes):
            output = read_f32(data / "outputs" / f"{probe.id}.processed.f32")
            known[key] = metrics.align(reference, output)[1]
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(known, indent=1))
    return known


# ------------------------------------------------------------------------------------------------
# Scoring
# ------------------------------------------------------------------------------------------------

_DNSMOS: metrics.Dnsmos | None = None


def _init_worker(downloads: str) -> None:
    global _DNSMOS
    os.environ["OMP_NUM_THREADS"] = "1"
    _DNSMOS = metrics.Dnsmos(Path(downloads) / "dnsmos_sig_bak_ovr.onnx", Path(downloads) / "dnsmos_p808.onnx")


def _score(task: tuple[str, str, str, str | None, int | None, tuple[int, int] | None]) -> dict:
    """`lag`: the output's known delay in samples; `None` aligns by correlation."""
    job_id, output_path, reference_path, noisy_path, lag, span = task
    output = read_f32(Path(output_path))
    reference = read_f32(Path(reference_path))
    noisy = read_f32(Path(noisy_path)) if noisy_path else None
    if lag is not None:
        output = output[lag:]
    result = metrics.measure(reference, output, _DNSMOS, noisy=noisy, align_output=lag is None, span=span)
    if lag is not None:
        result["latency_ms"] = lag / 48
    return {"id": job_id, **result}


def _edges(task: tuple[str, str, str, str | None, int | None, tuple[int, int] | None]) -> dict:
    """Only the cheap word-edge and gain measures, for `--refresh-edges`."""
    job_id, output_path, reference_path, _, lag, span = task
    output = read_f32(Path(output_path))
    reference = read_f32(Path(reference_path))
    if lag is None:
        output, _ = metrics.align(reference, output)
    else:
        output = np.pad(output[lag: lag + reference.size], (0, max(0, reference.size - output[lag:].size)))
    if span is not None:
        reference, output = reference[span[0]: span[1]], output[span[0]: span[1]]
    activity = metrics.voice_activity(reference)
    minutes = reference.size / metrics.RATE / 60
    return {"id": job_id, "gain_wobble_db": metrics.gain_wobble(reference, output, activity),
            "dropouts_per_min": metrics.dropouts_per_minute(reference, output, activity),
            "block_si_sdr": metrics.block_si_sdr(reference, output, activity),
            "coherent_sdr": metrics.coherent_sdr(reference, output),
            "pops_per_min": max(0, metrics.pop_count(output) - metrics.pop_count(reference)) / minutes,
            **metrics.speech_cuts(reference, output, activity),
            **metrics.octave_deviation(reference, output, activity),
            **metrics.edge_losses(reference, output, activity)}


def score_suite(jobs: list[Job], data: Path, processes: int, latencies: dict[str, int],
                include_inputs: bool = True, refresh_edges: bool = False) -> list[dict]:
    scores_path = data / "scores" / f"{jobs[0].suite}.json"
    known = {entry["id"]: entry for entry in json.loads(scores_path.read_text())} if scores_path.exists() else {}
    tasks = []
    seen_inputs = set()
    for job in jobs:
        processed = data / "outputs" / f"{job.id}.processed.f32"
        received = data / "outputs" / f"{job.id}.received.f32"
        if not processed.exists():
            continue
        noisy = str(job.noisy) if job.noisy else None
        if job.variant_json["codec"] is not None and job.score_against_processed:
            # The codec and the network against what was encoded.
            tasks.append((job.id, str(received), str(processed), None, None, job.span))
        elif job.variant_json["codec"] is not None:
            tasks.append((job.id, str(received), str(job.reference), noisy, None, job.span))
        else:
            tasks.append((job.id, str(processed), str(job.reference), noisy, latencies[latency_key(job)], job.span))
        input_id = f"{job.suite}/{job.condition}/input"
        if include_inputs and input_id not in seen_inputs and job.variant_json["codec"] is None:
            seen_inputs.add(input_id)
            tasks.append((input_id, str(job.microphone), str(job.reference), noisy, 0, job.span))
    if refresh_edges:
        refresh = [task for task in tasks if task[0] in known]
        with multiprocessing.Pool(processes) as pool:
            for result in pool.imap_unordered(_edges, refresh, chunksize=4):
                known[result["id"]].update(result)
        scores_path.write_text(json.dumps(list(known.values()), indent=1))
    tasks = [task for task in tasks if task[0] not in known]
    if tasks:
        with multiprocessing.Pool(processes, _init_worker, (str(data / "downloads"),)) as pool:
            for index, result in enumerate(pool.imap_unordered(_score, tasks, chunksize=2)):
                known[result["id"]] = result
                if (index + 1) % 50 == 0:
                    print(f"  scored {index + 1}/{len(tasks)}", file=sys.stderr)
        scores_path.parent.mkdir(parents=True, exist_ok=True)
        scores_path.write_text(json.dumps(list(known.values()), indent=1))
    return list(known.values())


# ------------------------------------------------------------------------------------------------
# Mixing, resampling and CPU
# ------------------------------------------------------------------------------------------------

def mix_suite(signals: Signals, data: Path, bench: Path) -> list[dict]:
    loud = [signals.clean(name, -16) for name in ["en_male_loud", "en_female_loud", "fr_male", "fr_female"]]
    scenes = {"two_loud_100": (loud[:2], [1.0, 1.0]), "three_loud_200": (loud[:3], [2.0, 2.0, 2.0]),
              "four_loud_150": (loud, [1.5, 1.5, 1.5, 1.5])}
    limiters = {"clip": {"kind": "clip"}, "product": {"kind": "product"},
                "lookahead": {"kind": "lookahead", "lookahead_ms": 1.5, "release_ms": 80, "ceiling_db": -1}}
    rust_jobs = []
    for scene, (voices, gains) in scenes.items():
        for limiter, spec in limiters.items():
            rust_jobs.append({"kind": "mix", "id": f"mix/{scene}/{limiter}", "voices": [str(v) for v in voices],
                              "gains": gains, "limiter": spec,
                              "output": str(data / "outputs" / "mix" / f"{scene}__{limiter}.f32")})
    (data / "outputs" / "mix").mkdir(parents=True, exist_ok=True)
    run_rust(bench, rust_jobs, data / "results" / "mix.json", 4)
    results = {entry["id"]: entry for entry in json.loads((data / "results" / "mix.json").read_text())}
    rows = []
    for scene, (voices, gains) in scenes.items():
        sources = [read_f32(v) * g for v, g in zip(voices, gains)]
        length = max(source.size for source in sources)
        ideal = sum(np.pad(source, (0, length - source.size)) for source in sources)
        for limiter in limiters:
            output = read_f32(data / "outputs" / "mix" / f"{scene}__{limiter}.f32")
            if limiter == "lookahead":
                output = output[int(1.5 * 48):]
            count = min(ideal.size, output.size)
            ideal_part, output_part = ideal[:count], output[:count]
            # Distortion: what a slowly varying gain cannot explain, in 20 ms blocks.
            blocks = count // 960
            residual = 0.0
            for block in range(blocks):
                a = ideal_part[block * 960:(block + 1) * 960]
                b = output_part[block * 960:(block + 1) * 960]
                gain = np.dot(a, b) / max(np.dot(a, a), 1e-12)
                residual += np.sum((b - gain * a) ** 2)
            rows.append({"id": f"mix/{scene}/{limiter}", "scene": scene, "limiter": limiter,
                         "overs_before_limiter": results[f"mix/{scene}/{limiter}"]["overs_before_limiter"],
                         "ideal_peak_dbfs": float(20 * np.log10(np.max(np.abs(ideal_part)))),
                         "distortion_db": float(10 * np.log10(max(residual, 1e-20) / np.sum(output_part ** 2))),
                         "mixing_ns_median": results[f"mix/{scene}/{limiter}"]["mixing_ns"]["median"]})
    return rows


def tone(frequency: float, rate: int, seconds: float = 2.0, level_db: float = -6.0) -> np.ndarray:
    time = np.arange(int(seconds * rate)) / rate
    return 10 ** (level_db / 20) * np.sin(2 * np.pi * frequency * time)


def thd_n(signal: np.ndarray, frequency: float, rate: int) -> float:
    """Everything but the fitted sine, against the sine: dB (THD+N)."""
    middle = signal[int(0.3 * rate): -int(0.3 * rate)]
    time = np.arange(middle.size) / rate
    best = math.inf
    for candidate in frequency * (1 + np.linspace(-2e-3, 2e-3, 81)):
        basis = np.stack([np.sin(2 * np.pi * candidate * time), np.cos(2 * np.pi * candidate * time)], axis=1)
        coefficients, *_ = np.linalg.lstsq(basis, middle, rcond=None)
        residual = middle - basis @ coefficients
        ratio = np.sum(residual ** 2) / max(np.sum((basis @ coefficients) ** 2), 1e-20)
        best = min(best, ratio)
    return float(10 * np.log10(max(best, 1e-20)))


def resample_suite(data: Path, bench: Path) -> list[dict]:
    root = data / "outputs" / "resample"
    root.mkdir(parents=True, exist_ok=True)
    cases = [  # name, input rate, output rate, interpolation, chunk, ratio, test frequencies
        ("capture_44k1_to_48k_sinc", 44_100, 48_000, "sinc", 441, 1.0, [1_000, 6_000, 12_000, 18_000, 20_000]),
        ("playback_48k_to_44k1_sinc", 48_000, 44_100, "sinc", 480, 1.0, [1_000, 6_000, 12_000, 18_000, 20_000, 23_000]),
        ("headset_16k_to_48k_sinc", 16_000, 48_000, "sinc", 160, 1.0, [1_000, 3_000, 6_000, 7_500]),
        ("steering_cubic_1.001", 48_000, 48_000, "cubic", 960, 1.001, [1_000, 6_000, 12_000, 18_000]),
        ("steering_cubic_1.005", 48_000, 48_000, "cubic", 960, 1.005, [1_000, 6_000, 12_000, 18_000]),
        ("steering_sinc_1.001", 48_000, 48_000, "sinc", 960, 1.001, [1_000, 6_000, 12_000, 18_000]),
    ]
    rust_jobs, plan = [], []
    (data / "results" / "resample.json").unlink(missing_ok=True)
    for name, input_rate, output_rate, interpolation, chunk, ratio, frequencies in cases:
        for frequency in frequencies:
            source = write_f32(root / f"{name}__{frequency}.in.f32", tone(frequency, input_rate))
            output = root / f"{name}__{frequency}.out.f32"
            rust_jobs.append({"kind": "resample", "id": f"resample/{name}/{frequency}", "input": str(source),
                              "input_rate": input_rate, "output_rate": output_rate, "interpolation": interpolation,
                              "chunk": chunk, "ratio": ratio, "output": str(output)})
            plan.append((name, frequency, output_rate, ratio, output))
    run_rust(bench, rust_jobs, data / "results" / "resample.json", 1)
    timings = {e["id"]: e["microseconds_per_10_ms"] for e in json.loads((data / "results" / "resample.json").read_text())}
    rows = []
    for name, frequency, output_rate, ratio, output in plan:
        signal = read_f32(output)
        played = frequency / ratio
        if played >= output_rate / 2:
            # Above the new Nyquist: whatever is left is aliasing.
            middle = signal[int(0.3 * output_rate): -int(0.3 * output_rate)]
            level = 10 * np.log10(max(np.mean(middle ** 2), 1e-20)) - 10 * np.log10(0.5 * 10 ** (-6 / 10))
            rows.append({"case": name, "frequency": frequency, "alias_db": float(level)})
        else:
            middle = signal[int(0.3 * output_rate): -int(0.3 * output_rate)]
            gain = 10 * np.log10(np.mean(middle ** 2) / (0.5 * 10 ** (-6 / 10)))
            rows.append({"case": name, "frequency": frequency, "thd_n_db": thd_n(signal, played, output_rate),
                         "gain_db": float(gain), "us_per_10_ms": timings.get(f"resample/{name}/{frequency}")})
    return rows


def cpu2_suite(signals: Signals, data: Path, bench: Path) -> list[dict]:
    """Iteration 2's chains, one thread, the same clip as `cpu_suite`."""
    microphone = signals.noisy("en_male", "fan", 10)
    rust_jobs = [{"kind": "pipeline", "id": f"cpu2/{name}", "microphone": str(microphone),
                  "variant": {"chain": spec["chain"], "gate": spec.get("gate", {}), "codec": spec.get("codec")}}
                 for name, spec in {**FIDELITY, **FIDELITY_B, **FIDELITY_C}.items() if "dfn" not in spec]
    (data / "results" / "cpu2.json").unlink(missing_ok=True)
    run_rust(bench, rust_jobs, data / "results" / "cpu2.json", 1)
    return json.loads((data / "results" / "cpu2.json").read_text())


def cpu_suite(signals: Signals, data: Path, bench: Path) -> list[dict]:
    """Each stage alone on one thread, on one 28 s noisy clip, so the timings are comparable."""
    microphone = signals.noisy("en_male", "fan", 10)
    root = data / "outputs" / "cpu"
    root.mkdir(parents=True, exist_ok=True)
    chains = {
        "chain_bare (HPF only)": {"aec": False, "denoiser": "off", "agc": False},
        "chain_aec": {"denoiser": "off", "agc": False},
        "chain_aec_agc": {"denoiser": "off"},
        "chain_product (AEC+RNNoise+AGC)": {},
        "chain_webrtc_moderate": {"denoiser": "webrtc-moderate"},
        "chain_webrtc_veryhigh": {"denoiser": "webrtc-veryhigh"},
        "chain_rnnoise_agc_after": {"agc_after_denoiser": True},
    }
    codecs = {
        "opus_b32_product": {},
        "opus_b32_c10": {"complexity": 10},
        "opus_b64": {"bitrate": 64_000},
        "opus_b96": {"bitrate": 96_000},
        "opus_b64_dred": {"bitrate": 64_000, "dred_frames": 50, "dred": True},
        "decoder_c5_deep_plc": {"decoder_complexity": 5, "network": {"loss": "random", "loss_fraction": 0.1}},
        "decoder_c7_nolace": {"decoder_complexity": 7, "network": {"loss": "random", "loss_fraction": 0.1}},
        "decoder_c0_loss10": {"network": {"loss": "random", "loss_fraction": 0.1}},
        "decoder_c6_lace": {"decoder_complexity": 6},
    }
    rust_jobs = [{"kind": "info", "id": "info"}]
    for name, chain in chains.items():
        rust_jobs.append({"kind": "pipeline", "id": f"cpu/{name}", "microphone": str(microphone),
                          "variant": {"chain": chain, "gate": {}, "codec": None}, "output_processed": None})
    for name, codec in codecs.items():
        rust_jobs.append({"kind": "pipeline", "id": f"cpu/{name}", "microphone": str(microphone),
                          "variant": {"chain": {"aec": False, "denoiser": "off", "agc": False}, "gate": {},
                                      "codec": codec}})
    run_rust(bench, rust_jobs, data / "results" / "cpu.json", 1)
    return json.loads((data / "results" / "cpu.json").read_text())


# ------------------------------------------------------------------------------------------------
# Tables
# ------------------------------------------------------------------------------------------------

def mean(values) -> float:
    values = [v for v in values if v is not None and not (isinstance(v, float) and math.isnan(v))]
    return float(np.mean(values)) if values else math.nan


def table(rows: list[list], header: list[str]) -> str:
    def cell(value) -> str:
        if isinstance(value, float):
            return "n/a" if math.isnan(value) else f"{value:.2f}"
        return str(value)
    lines = ["| " + " | ".join(header) + " |", "|" + "---|" * len(header)]
    lines += ["| " + " | ".join(cell(v) for v in row) + " |" for row in rows]
    return "\n".join(lines)


def by_variant(scores: list[dict], keys: list[str], select=lambda entry: True) -> dict[str, dict[str, float]]:
    groups: dict[str, list[dict]] = {}
    for entry in scores:
        if "#" in entry["id"] or not select(entry):
            continue
        variant = entry["id"].split("/")[-1]
        groups.setdefault(variant, []).append(entry)
    return {variant: {key: mean(e.get(key) for e in entries) for key in keys} | {"n": len(entries)}
            for variant, entries in groups.items()}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--data", type=Path, required=True)
    parser.add_argument("--bench", type=Path, required=True, help="the voice_bench example binary")
    parser.add_argument("--dfn", type=Path, help="the voice-bench-dfn binary (tools/voice-bench/dfn)")
    parser.add_argument("--suites", default="denoise,dissect,levels,gate,echo,reverb,codec,network,drift,mix,resample,cpu")
    parser.add_argument("--threads", type=int, default=max(1, (os.cpu_count() or 2) - 4))
    parser.add_argument("--refresh-edges", action="store_true",
                        help="recompute only the word-edge and gain measures of existing scores")
    arguments = parser.parse_args()
    data = arguments.data.resolve()
    signals = Signals(data)
    suites = arguments.suites.split(",")
    report: dict[str, object] = {}
    builders = {
        "denoise": lambda: denoise_suite(signals, [v for v in CHAINS if arguments.dfn or not v.startswith("dfn")]),
        "levels": lambda: levels_suite(signals),
        "gate": lambda: gate_suite(signals),
        "echo": lambda: echo_suite(signals),
        "reverb": lambda: reverb_suite(signals),
        "codec": lambda: codec_suite(signals),
        "network": lambda: network_suite(signals),
        "drift": lambda: drift_suite(signals),
        "dissect": lambda: dissect_suite(signals),
        "fidelity": lambda: fidelity_jobs(signals, "fidelity", FIDELITY),
        "fidelity_b": lambda: fidelity_jobs(signals, "fidelity_b", FIDELITY_B),
        "fidelity_c": lambda: fidelity_jobs(signals, "fidelity_c", FIDELITY_C),
    }
    for suite in suites:
        print(f"== {suite}", file=sys.stderr)
        if suite == "cpu2":
            report["cpu2"] = cpu2_suite(signals, data, arguments.bench)
            continue
        if suite in builders:
            jobs = builders[suite]()
            if suite == "echo":
                for job in jobs:
                    job.span = (int((LEAD_SECONDS + 12) * RATE), int((LEAD_SECONDS + 24) * RATE))
            run_suite(jobs, data, arguments.bench, arguments.dfn, arguments.threads)
            latencies = measure_latencies(jobs, signals, data, arguments.bench, arguments.dfn)
            score_suite(jobs, data, arguments.threads, latencies, refresh_edges=arguments.refresh_edges)
            if suite == "echo":
                report["echo_erle"] = echo_return_loss(jobs, data)
        elif suite == "mix":
            report["mix"] = mix_suite(signals, data, arguments.bench)
        elif suite == "resample":
            report["resample"] = resample_suite(data, arguments.bench)
        elif suite == "cpu":
            report["cpu"] = cpu_suite(signals, data, arguments.bench)
    (data / "scores").mkdir(parents=True, exist_ok=True)
    extra_path = data / "scores" / "extra.json"
    extra = json.loads(extra_path.read_text()) if extra_path.exists() else {}
    extra.update(report)
    extra_path.write_text(json.dumps(extra, indent=1))


def echo_return_loss(jobs: list[Job], data: Path) -> list[dict]:
    """ERLE while only the far end talks (5 to 15 s: after 2 s of convergence)."""
    rows = []
    for job in jobs:
        microphone = read_f32(job.microphone)
        output = read_f32(data / "outputs" / f"{job.id}.processed.f32")
        span = slice(int((LEAD_SECONDS + 2) * RATE), int((LEAD_SECONDS + 12) * RATE))
        erle = 10 * np.log10(np.mean(microphone[span] ** 2) / max(np.mean(output[span] ** 2), 1e-20))
        rows.append({"id": job.id, "erle_db": float(erle),
                     "residual_echo_dbfs": float(10 * np.log10(max(np.mean(output[span] ** 2), 1e-20)))})
    return rows


if __name__ == "__main__":
    main()
