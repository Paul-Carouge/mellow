"""Objective measures of one processed voice against its clean reference (48 kHz mono float).

Standard measures: PESQ-WB (ITU-T P.862.2), STOI, SI-SDR, DNSMOS P.835 and P.808 (Microsoft's
non-intrusive models, run locally with onnxruntime). The bench's own measures, for what the owner
hears as faults: syllables cut by a gate or a suppressor (energy lost in the first and last 50 ms
of each word against the middle of the word), gain pumping (how fast the gain applied to the voice
wobbles), noise-floor breathing, clicks (1 ms high-frequency bursts the reference does not have),
dropouts (10 ms frames that vanish inside speech) and spectral balance above 8 kHz.
"""

from __future__ import annotations

import math
from functools import lru_cache
from pathlib import Path

import librosa
import numpy as np
import onnxruntime
import scipy.ndimage
import scipy.signal
from pesq import pesq
from pystoi import stoi

RATE = 48_000
FRAME = 480  # 10 ms
DB_FLOOR = -120.0


def decibels(power: np.ndarray | float) -> np.ndarray | float:
    return 10 * np.log10(np.maximum(power, 10 ** (DB_FLOOR / 10)))


def frame_power(signal: np.ndarray, frame: int = FRAME) -> np.ndarray:
    count = signal.size // frame
    return (signal[: count * frame].reshape(count, frame) ** 2).mean(axis=1)


def active_level(signal: np.ndarray) -> float:
    """Speech level over active 10 ms frames (a simple ITU-T P.56): dBFS."""
    power = frame_power(signal)
    level = decibels(power)
    threshold = max(-70.0, np.percentile(level, 99) - 35.0)
    active = level > threshold
    return float(decibels(power[active].mean())) if active.any() else DB_FLOOR


def voice_activity(reference: np.ndarray) -> np.ndarray:
    """Active 10 ms frames of the clean reference (relative threshold, no hangover)."""
    level = decibels(frame_power(reference))
    threshold = max(-65.0, np.percentile(level, 99) - 35.0)
    return level > threshold


def silent_frames(activity: np.ndarray, margin_frames: int = 15) -> np.ndarray:
    """Frames at least `margin` away from any speech, skipping the first second (adaptation)."""
    near_speech = scipy.ndimage.binary_dilation(activity, iterations=margin_frames)
    silent = ~near_speech
    silent[:100] = False
    return silent


def align(reference: np.ndarray, output: np.ndarray, maximum_lag_seconds: float = 0.8) -> tuple[np.ndarray, int]:
    """Shifts `output` so it lines up with `reference`; returns it (reference's length) and the lag."""
    decimation = 4
    ref = reference[::decimation]
    out = output[::decimation]
    correlation = scipy.signal.correlate(out, ref, mode="full", method="fft")
    lags = np.arange(-ref.size + 1, out.size)
    window = (lags >= 0) & (lags <= int(maximum_lag_seconds * RATE / decimation))
    coarse = int(lags[window][np.argmax(np.abs(correlation[window]))]) * decimation
    # Refine at full rate around the coarse lag.
    best, best_value = coarse, -np.inf
    segment = reference[RATE: RATE * 9] if reference.size > RATE * 9 else reference
    start = RATE if reference.size > RATE * 9 else 0
    for lag in range(max(0, coarse - decimation), coarse + decimation + 1):
        candidate = output[start + lag: start + lag + segment.size]
        if candidate.size < segment.size:
            continue
        value = abs(float(np.dot(candidate, segment)))
        if value > best_value:
            best, best_value = lag, value
    shifted = output[best: best + reference.size]
    if shifted.size < reference.size:
        shifted = np.pad(shifted, (0, reference.size - shifted.size))
    return shifted, best


def si_sdr(reference: np.ndarray, output: np.ndarray) -> float:
    reference = reference - reference.mean()
    output = output - output.mean()
    scale = np.dot(output, reference) / max(np.dot(reference, reference), 1e-20)
    target = scale * reference
    noise = output - target
    return float(10 * np.log10(max(np.dot(target, target), 1e-20) / max(np.dot(noise, noise), 1e-20)))


def to_16k(signal: np.ndarray) -> np.ndarray:
    return librosa.resample(signal, orig_sr=RATE, target_sr=16_000, res_type="soxr_hq")


def pesq_wb(reference16: np.ndarray, output16: np.ndarray) -> float:
    try:
        return float(pesq(16_000, reference16, output16, "wb"))
    except Exception:  # noqa: BLE001 - PESQ refuses silent or utterance-less output: no score.
        return math.nan


def stoi_score(reference16: np.ndarray, output16: np.ndarray) -> float:
    return float(stoi(reference16, output16, 16_000, extended=False))


class Dnsmos:
    """DNSMOS P.835 (SIG, BAK, OVRL) and P.808, as microsoft/DNS-Challenge's dnsmos_local.py."""

    INPUT_SECONDS = 9.01

    def __init__(self, primary_model: Path, p808_model: Path) -> None:
        options = onnxruntime.SessionOptions()
        options.intra_op_num_threads = 1
        options.inter_op_num_threads = 1
        self.primary = onnxruntime.InferenceSession(str(primary_model), options, providers=["CPUExecutionProvider"])
        self.p808 = onnxruntime.InferenceSession(str(p808_model), options, providers=["CPUExecutionProvider"])

    @staticmethod
    def _melspec(audio: np.ndarray) -> np.ndarray:
        mel = librosa.feature.melspectrogram(y=audio, sr=16_000, n_fft=321, hop_length=160, n_mels=120)
        return ((librosa.power_to_db(mel, ref=np.max) + 40) / 40).T

    @staticmethod
    def _polyfit(sig: float, bak: float, ovr: float) -> tuple[float, float, float]:
        p_ovr = np.poly1d([-0.06766283, 1.11546468, 0.04602535])
        p_sig = np.poly1d([-0.08397278, 1.22083953, 0.0052439])
        p_bak = np.poly1d([-0.13166888, 1.60915514, -0.39604546])
        return float(p_sig(sig)), float(p_bak(bak)), float(p_ovr(ovr))

    def __call__(self, audio16: np.ndarray) -> dict[str, float]:
        length = int(self.INPUT_SECONDS * 16_000)
        audio = audio16.astype(np.float32)
        while audio.size < length:
            audio = np.append(audio, audio)
        hops = int(np.floor(audio.size / 16_000) - self.INPUT_SECONDS) + 1
        scores = []
        for index in range(hops):
            segment = audio[index * 16_000: index * 16_000 + length]
            if segment.size < length:
                continue
            sig, bak, ovr = self.primary.run(None, {"input_1": segment[np.newaxis, :]})[0][0]
            p808 = self.p808.run(None, {"input_1": self._melspec(segment[:-160]).astype(np.float32)[np.newaxis]})[0][0][0]
            scores.append((*self._polyfit(sig, bak, ovr), float(p808)))
        mean = np.mean(scores, axis=0)
        return {"dnsmos_sig": mean[0], "dnsmos_bak": mean[1], "dnsmos_ovrl": mean[2], "dnsmos_p808": mean[3]}


@lru_cache(maxsize=1)
def high_pass_3k() -> np.ndarray:
    return scipy.signal.butter(4, 3_000, "highpass", fs=RATE, output="sos")


@lru_cache(maxsize=1)
def high_pass_150() -> np.ndarray:
    return scipy.signal.butter(4, 150, "highpass", fs=RATE, output="sos")


def speech_band(signal: np.ndarray) -> np.ndarray:
    """Above 150 Hz: the edge and gain measures must not count rumble a high-pass removes."""
    return scipy.signal.sosfilt(high_pass_150(), signal)


def click_count(signal: np.ndarray) -> int:
    """1 ms high-frequency bursts at least 20 dB over the surrounding 30 ms, above -55 dBFS."""
    high = scipy.signal.sosfilt(high_pass_3k(), signal)
    step = 24  # 0.5 ms
    energy = scipy.ndimage.uniform_filter1d(high ** 2, size=48)[::step]
    background = scipy.ndimage.median_filter(energy, size=61)
    is_click = (energy > 100 * np.maximum(background, 1e-12)) & (energy > 10 ** (-55 / 10))
    starts = np.flatnonzero(is_click & ~np.roll(is_click, 1))
    if starts.size == 0:
        return 0
    # Bursts closer than 5 ms are one click.
    return int(1 + np.count_nonzero(np.diff(starts) > 10))


def edge_losses(reference: np.ndarray, output: np.ndarray, activity: np.ndarray) -> dict[str, float]:
    """Energy lost at word starts and ends against the middle of the same word (gain-neutral).

    Words are runs of active reference frames after at least 100 ms of inactivity; each edge
    window is 50 ms, the steady window 150 to 300 ms inside the word. Both signals are measured
    above 150 Hz.
    """
    ref_power = frame_power(speech_band(reference))
    out_power = frame_power(speech_band(output))
    count = min(activity.size, ref_power.size, out_power.size)
    activity = activity[:count]
    smoothed = scipy.ndimage.binary_closing(activity, iterations=5)  # bridge 50 ms gaps inside words
    edges = np.diff(smoothed.astype(int))
    starts = np.flatnonzero(edges == 1) + 1
    ends = np.flatnonzero(edges == -1) + 1

    def gain(first: int, last: int) -> float:
        reference_power = ref_power[first:last].sum()
        return float(decibels(out_power[first:last].sum()) - decibels(reference_power)) if reference_power > 1e-9 else math.nan

    onset, offset = [], []
    for start in starts:
        if start < 10 or not (smoothed[max(0, start - 10): start] == 0).all():
            continue
        end = next((e for e in ends if e > start), count)
        if end - start < 30:
            continue
        steady = gain(start + 15, min(start + 30, end))
        onset.append(steady - gain(start, start + 5))
    for end in ends:
        start = max((s for s in starts if s < end), default=0)
        if end - start < 30 or end + 10 > count:
            continue
        steady = gain(max(start, end - 30), end - 15)
        offset.append(steady - gain(end - 5, end))
    # A fully muted edge counts as 40 dB, so one silenced word cannot dominate a mean.
    onset = np.clip([value for value in onset if np.isfinite(value)], -40, 40)
    offset = np.clip([value for value in offset if np.isfinite(value)], -40, 40)
    return {
        "onset_loss_db": float(np.median(onset)) if onset.size else math.nan,
        "offset_loss_db": float(np.median(offset)) if offset.size else math.nan,
        "cut_onsets_pct": float(100 * np.mean(onset > 6)) if onset.size else math.nan,
        "cut_offsets_pct": float(100 * np.mean(offset > 6)) if offset.size else math.nan,
        "words": int(onset.size),
    }


def gain_wobble(reference: np.ndarray, output: np.ndarray, activity: np.ndarray) -> float:
    """Spread (dB) of the gain applied to the voice in 50 ms steps, around its 1 s trend."""
    ref = decibels(frame_power(speech_band(reference), 2_400))
    out = decibels(frame_power(speech_band(output), 2_400))
    active = activity[: activity.size // 5 * 5].reshape(-1, 5).all(axis=1)
    count = min(ref.size, out.size, active.size)
    gain = (out - ref)[:count]
    trend = scipy.ndimage.median_filter(gain, size=21)
    wobble = (gain - trend)[active[:count]]
    return float(np.std(wobble)) if wobble.size > 10 else math.nan


def dropouts_per_minute(reference: np.ndarray, output: np.ndarray, activity: np.ndarray) -> float:
    """Runs of 20 ms or more inside speech where the output is 20 dB under the reference.

    A jitter buffer re-anchors its delay after each pause, so every 1 s chunk is aligned on its
    own (within 80 ms of the global alignment) before comparing: a moved delay is not a hole.
    """
    chunk, search = RATE, int(0.08 * RATE)
    count = min(reference.size, output.size) // FRAME
    gap = np.zeros(count, dtype=bool)
    for start in range(0, count * FRAME - chunk, chunk):
        ref = reference[start: start + chunk]
        frames = slice(start // FRAME, (start + chunk) // FRAME)
        if not activity[frames].any() or np.dot(ref, ref) < 1e-10:
            continue
        lo, hi = max(0, start - search), min(output.size, start + chunk + search)
        window = output[lo:hi]
        correlation = scipy.signal.correlate(window, ref, mode="valid", method="fft")
        best = lo + int(np.argmax(np.abs(correlation)))
        local = output[best: best + chunk]
        if local.size < chunk:
            continue
        ref_db = decibels(frame_power(ref))
        out_db = decibels(frame_power(local))
        gap[frames] = activity[frames] & (out_db < ref_db - 20)
    runs = np.diff(np.concatenate([[0], gap.astype(int), [0]]))
    lengths = np.flatnonzero(runs == -1) - np.flatnonzero(runs == 1)
    return float(np.count_nonzero(lengths >= 2) / (count / 6_000))


def coherent_sdr(reference: np.ndarray, output: np.ndarray) -> float:
    """Signal-to-distortion ratio blind to phase: from the magnitude-squared coherence C between
    reference and output (21 ms segments), SDR(f) = C / (1 - C), averaged over 100 Hz to 12 kHz
    weighted by the voice's spectrum. A fixed filter (a high-pass's phase turn, WebRTC's band
    split) costs nothing; noise left in, or a gain that moves within words, does."""
    frequencies, coherence = scipy.signal.coherence(reference, output, fs=RATE, nperseg=1_024)
    _, weight = scipy.signal.welch(reference, fs=RATE, nperseg=1_024)
    band = (frequencies >= 100) & (frequencies <= 12_000)
    coherence = np.clip(coherence[band], 0.0, 0.9999)
    ratio = coherence / (1 - coherence)
    return float(10 * np.log10(np.sum(weight[band] * ratio) / np.sum(weight[band])))


@lru_cache(maxsize=1)
def high_pass_250() -> np.ndarray:
    return scipy.signal.butter(4, 250, "highpass", fs=RATE, output="sos")


def block_si_sdr(reference: np.ndarray, output: np.ndarray, activity: np.ndarray) -> float:
    """SI-SDR over 1 s blocks that hold speech, averaged: fair to a slowly moving gain (AGC).

    Both signals are first high-passed at 250 Hz without phase shift: a rumble filter's phase
    turn under 200 Hz changes the waveform a lot and the sound not at all.
    """
    reference = scipy.signal.sosfiltfilt(high_pass_250(), reference)
    output = scipy.signal.sosfiltfilt(high_pass_250(), output)
    values = []
    for start in range(0, min(reference.size, output.size) - RATE + 1, RATE):
        frames = activity[start // FRAME: (start + RATE) // FRAME]
        if frames.mean() < 0.3:
            continue
        values.append(si_sdr(reference[start: start + RATE], output[start: start + RATE]))
    return float(np.mean(values)) if values else math.nan


def speech_cuts(reference: np.ndarray, output: np.ndarray, activity: np.ndarray) -> dict[str, float]:
    """Cuts: 50 ms speech segments whose gain falls more than 6 dB under the clip's median gain
    (above 150 Hz, so gentle rumble removal does not count), and the mean energy so lost."""
    ref = decibels(frame_power(speech_band(reference), 2_400))
    out = decibels(frame_power(speech_band(output), 2_400))
    active = activity[: activity.size // 5 * 5].reshape(-1, 5).mean(axis=1) > 0.6
    count = min(ref.size, out.size, active.size)
    gain = (out - ref)[:count][active[:count]]
    if gain.size < 10:
        return {"cut_segments_pct": math.nan, "lost_speech_db": math.nan}
    deficit = np.median(gain) - gain
    return {"cut_segments_pct": float(100 * np.mean(deficit > 6)),
            "lost_speech_db": float(np.mean(np.clip(deficit, 0, 40)))}


OCTAVES = [63, 125, 250, 500, 1_000, 2_000, 4_000, 8_000, 16_000]


def octave_deviation(reference: np.ndarray, output: np.ndarray, activity: np.ndarray) -> dict[str, float]:
    """Long-term spectrum of the speech, output against reference, per octave band (dB), with
    the 250 Hz to 4 kHz mean taken out: positive is too much, negative too little."""
    frames = np.flatnonzero(activity[: min(reference.size, output.size) // FRAME])
    if frames.size < 50:
        return {}
    def spectrum(signal: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
        pieces = np.stack([signal[f * FRAME: f * FRAME + 2 * FRAME] for f in frames
                           if f * FRAME + 2 * FRAME <= signal.size])
        power = (np.abs(np.fft.rfft(pieces * np.hanning(2 * FRAME), axis=1)) ** 2).mean(axis=0)
        return np.fft.rfftfreq(2 * FRAME, 1 / RATE), power
    frequencies, ref_power = spectrum(reference)
    _, out_power = spectrum(output)
    deviations = {}
    for centre in OCTAVES:
        band = (frequencies >= centre / math.sqrt(2)) & (frequencies < min(centre * math.sqrt(2), 24_000))
        deviations[centre] = float(decibels(out_power[band].sum()) - decibels(max(ref_power[band].sum(), 1e-20)))
    middle = np.mean([deviations[c] for c in [250, 500, 1_000, 2_000, 4_000]])
    result = {f"octave_{c}": deviations[c] - middle for c in OCTAVES}
    result["spectral_deviation_db"] = float(np.sqrt(np.mean([result[f"octave_{c}"] ** 2
                                                            for c in OCTAVES[1:8]])))
    return result


@lru_cache(maxsize=1)
def low_pass_200() -> np.ndarray:
    """60 to 200 Hz: plosive thumps, without the sub-bass rumble a high-pass rightly removes."""
    return scipy.signal.butter(4, [60, 200], "bandpass", fs=RATE, output="sos")


@lru_cache(maxsize=1)
def band_4k_16k() -> np.ndarray:
    return scipy.signal.butter(4, [4_000, 16_000], "bandpass", fs=RATE, output="sos")


def pop_count(signal: np.ndarray) -> int:
    """Low-frequency thumps: 5 ms bursts in 60 to 200 Hz at least 15 dB over the surrounding 200 ms
    and above -45 dBFS (plosive pops, a gate or DTX snapping shut on a low tone)."""
    low = scipy.signal.sosfilt(low_pass_200(), signal)
    step = 120  # 2.5 ms
    energy = scipy.ndimage.uniform_filter1d(low ** 2, size=240)[::step]
    background = scipy.ndimage.median_filter(energy, size=81)
    is_pop = (energy > 31.6 * np.maximum(background, 1e-12)) & (energy > 10 ** (-45 / 10))
    starts = np.flatnonzero(is_pop & ~np.roll(is_pop, 1))
    return 0 if starts.size == 0 else int(1 + np.count_nonzero(np.diff(starts) > 8))


def hiss_level(output: np.ndarray, silent: np.ndarray) -> float:
    """The 4 to 16 kHz level in the silences between words (dBFS): breath of the noise floor."""
    high = scipy.signal.sosfilt(band_4k_16k(), output)
    power = frame_power(high)
    count = min(power.size, silent.size)
    chosen = power[:count][silent[:count]]
    return float(decibels(chosen.mean())) if chosen.size else math.nan


def band_balance(signal: np.ndarray) -> float:
    """Energy 8 to 20 kHz against 300 Hz to 4 kHz, dB."""
    frequencies, power = scipy.signal.welch(signal, fs=RATE, nperseg=4_096)
    high = power[(frequencies >= 8_000) & (frequencies <= 20_000)].sum()
    low = power[(frequencies >= 300) & (frequencies <= 4_000)].sum()
    return float(decibels(high) - decibels(low))


def measure(reference: np.ndarray, output: np.ndarray, dnsmos: Dnsmos | None,
            noisy: np.ndarray | None = None, align_output: bool = True,
            span: tuple[int, int] | None = None) -> dict[str, float]:
    """Every measure of `output` against `reference` (both 48 kHz); `span` limits to samples."""
    lag = 0
    if align_output:
        output, lag = align(reference, output)
    else:
        output = np.pad(output[: reference.size], (0, max(0, reference.size - output.size)))
    if span is not None:
        reference, output = reference[span[0]: span[1]], output[span[0]: span[1]]
        noisy = noisy[span[0]: span[1]] if noisy is not None else None
    activity = voice_activity(reference)
    silent = silent_frames(activity)
    out_power = frame_power(output)
    count = min(activity.size, out_power.size)
    out_speech = float(decibels(out_power[:count][activity[:count]].mean()))
    out_silence = float(decibels(out_power[:count][silent[:count]].mean())) if silent[:count].any() else math.nan
    reference16, output16 = to_16k(reference), to_16k(output)
    result = {
        "latency_ms": lag / 48,
        "pesq_wb": pesq_wb(reference16, output16),
        "stoi": stoi_score(reference16, output16),
        "si_sdr": si_sdr(reference, output),
        "speech_dbfs": out_speech,
        "residual_dbfs": out_silence,
        "residual_re_speech_db": out_silence - out_speech,
        "clicks_per_min": max(0, click_count(output) - click_count(reference)) / (reference.size / RATE / 60),
        "gain_wobble_db": gain_wobble(reference, output, activity),
        "dropouts_per_min": dropouts_per_minute(reference, output, activity),
        "hf_balance_db": band_balance(output) - band_balance(reference),
        "block_si_sdr": block_si_sdr(reference, output, activity),
        "coherent_sdr": coherent_sdr(reference, output),
        "hiss_dbfs": hiss_level(output, silent),
        "pops_per_min": max(0, pop_count(output) - pop_count(reference)) / (reference.size / RATE / 60),
        **speech_cuts(reference, output, activity),
        **octave_deviation(reference, output, activity),
        **edge_losses(reference, output, activity),
    }
    if noisy is not None:
        in_power = frame_power(noisy)
        in_speech = float(decibels(in_power[:count][activity[:count]].mean()))
        in_silence = float(decibels(in_power[:count][silent[:count]].mean())) if silent[:count].any() else math.nan
        result["snr_gain_db"] = (out_speech - out_silence) - (in_speech - in_silence)
    if dnsmos is not None:
        result.update(dnsmos(output16))
    return result
