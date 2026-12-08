"""Builds the bench's local listening page: a selection of conditions, every version at the same
loudness (ITU-R BS.1770, -26 LUFS), aligned, as 48 kHz WAV next to a self-contained index.html
with A/B switching that keeps the position, an optional blind mode, and the numbers.

    uv run python -I listen.py --data <dir> --out <dir>/../listen [--recommended <variant>]
"""

from __future__ import annotations

import argparse
import html
import json
import math
import sys
from pathlib import Path

import numpy as np
import scipy.signal
import soundfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench  # noqa: E402
import metrics  # noqa: E402

RATE = 48_000
TARGET_LUFS = -26.0
EXCERPT = (1.5, 15.0)  # seconds: a little noise before the first word, then speech

LABELS = {
    "clean": "Référence propre",
    "input": "Entrée bruitée",
    "product": "Actuel",
    "no_ns": "Sans débruiteur",
    "webrtc_moderate": "WebRTC NS « Standard »",
    "webrtc_veryhigh": "WebRTC NS très fort",
    "rnnoise_agc_after": "RNNoise puis AGC",
    "dfn3": "DeepFilterNet 3",
    "dfn3_att30": "DeepFilterNet 3 (limite 30 dB)",
    "sent": "Envoyé (avant réseau)",
    "deep_plc": "Deep PLC (décodeur complexité 5)",
    "b64_dred_deep_plc": "64 kbit/s + DRED + deep PLC",
    "automatic": "Sans gate (défaut)",
    "threshold_50": "Gate actuel −50 dB",
    "smooth_50_lookahead": "Gate doux −50 dB, anticipation 20 ms",
    "agc_slow": "AGC lent (3 dB/s)",
    "b24": "Opus 24 kbit/s",
    "b48": "Opus 48 kbit/s",
    "b64": "Opus 64 kbit/s",
    "b32_fullband": "Opus 32 kbit/s pleine bande",
    "b32_dtx_off": "Opus 32 kbit/s sans DTX",
}

GROUPS = [
    # (suite, condition, title, versions); "clean" and "input" are the reference and the microphone.
    ("denoise", "en_female__keyboard__10", "Clavier mécanique, 10 dB (voix féminine, anglais)", None),
    ("denoise", "fr_male__fan__5", "Ventilateur, 5 dB (voix masculine, français)", None),
    ("denoise", "en_male__babble__5", "Brouhaha, 5 dB (voix masculine, anglais)", None),
    ("denoise", "fr_female__dog__10", "Chiens, 10 dB (voix féminine, français)", None),
    ("denoise", "en_female__street__0", "Rue sous la pluie, 0 dB (voix féminine, anglais)", None),
    ("denoise", "fr_male__children__5", "Aire de jeux, 5 dB (voix masculine, français)", None),
    ("denoise", "en_male__mouse_click__10", "Clics de souris, 10 dB (voix masculine, anglais)", None),
    ("gate", "en_male__keyboard_15", "Gate : clavier à 15 dB (mots coupés ?)",
     ["clean", "input", "automatic", "threshold_50", "smooth_50_lookahead"]),
    ("levels", "fr_male__-42", "Voix très faible (−42 dBFS) : gain automatique",
     ["clean", "input", "product", "rnnoise_agc_after", "agc_slow"]),
    ("network", "fr_female__bursts_10__jitter_60", "Réseau : 10 % de pertes en rafales, gigue 60 ms",
     ["sent", "product", "deep_plc", "b64_dred_deep_plc"]),
    ("network", "en_male__random_20__jitter_20", "Réseau : 20 % de pertes aléatoires, gigue 20 ms",
     ["sent", "product", "deep_plc", "b64_dred_deep_plc"]),
    ("codec", "en_female__clean", "Débit Opus (voix propre, après la chaîne actuelle)",
     ["sent", "b24", "product", "b32_dtx_off", "b48", "b64"]),
]
DENOISE_VERSIONS = ["clean", "input", "product", "no_ns", "webrtc_moderate", "webrtc_veryhigh",
                    "rnnoise_agc_after", "dfn3", "dfn3_att30"]
SHOWN = [("pesq_wb", "PESQ-WB"), ("stoi", "STOI"), ("dnsmos_sig", "SIG"), ("dnsmos_bak", "BAK"),
         ("dnsmos_ovrl", "OVRL"), ("residual_re_speech_db", "Bruit résiduel / voix (dB)"),
         ("onset_loss_db", "Perte début de mot (dB)"), ("clicks_per_min", "Clics/min"),
         ("dropouts_per_min", "Trous/min")]


def k_weighted(signal: np.ndarray) -> np.ndarray:
    """BS.1770's K-weighting at 48 kHz (its published coefficients)."""
    shelf = scipy.signal.lfilter([1.53512485958697, -2.69169618940638, 1.19839281085285],
                                 [1.0, -1.69065929318241, 0.73248077421585], signal)
    return scipy.signal.lfilter([1.0, -2.0, 1.0], [1.0, -1.99004745483398, 0.99007225036621], shelf)


def loudness(signal: np.ndarray) -> float:
    """Integrated loudness (LUFS) with BS.1770's absolute and relative gates."""
    weighted = k_weighted(signal)
    block, step = int(0.4 * RATE), int(0.1 * RATE)
    powers = np.array([np.mean(weighted[start:start + block] ** 2)
                       for start in range(0, weighted.size - block + 1, step)])
    loud = -0.691 + 10 * np.log10(np.maximum(powers, 1e-20))
    gated = powers[loud > -70]
    if gated.size == 0:
        return -70.0
    relative = -0.691 + 10 * np.log10(gated.mean()) - 10
    gated = powers[(loud > -70) & (loud > relative)]
    return float(-0.691 + 10 * np.log10(gated.mean()))


def export(signal: np.ndarray, path: Path) -> None:
    excerpt = signal[int(EXCERPT[0] * RATE): int(EXCERPT[1] * RATE)]
    gain = 10 ** ((TARGET_LUFS - loudness(excerpt)) / 20)
    excerpt = excerpt * gain
    peak = np.max(np.abs(excerpt))
    if peak > 0.99:
        print(f"warning: {path.name} peaks at {20 * np.log10(peak):.1f} dBFS after loudness matching", file=sys.stderr)
        excerpt = np.clip(excerpt, -0.99, 0.99)
    soundfile.write(path, excerpt.astype(np.float32), RATE, subtype="PCM_16")


FIDELITY_SCENES = [
    ("en_male__clean", "Voix propre, sans bruit (voix masculine, anglais) : la chaîne doit être transparente"),
    ("en_female__keyboard__10", "Clavier mécanique, 10 dB (voix féminine, anglais)"),
    ("fr_male__fan__5", "Ventilateur, 5 dB (voix masculine, français)"),
    ("en_male__babble__5", "Brouhaha, 5 dB (voix masculine, anglais)"),
    ("fr_female__dog__10", "Chiens, 10 dB (voix féminine, français)"),
    ("en_female__street__5", "Rue sous la pluie, 5 dB (voix féminine, anglais)"),
    ("fr_male__children__10", "Aire de jeux, 10 dB (voix masculine, français)"),
    ("fr_female__fan__20", "Ventilateur léger, 20 dB (voix féminine, français)"),
]
FIDELITY_SHOWN = [("coherent_sdr", "SDR hors phase (dB)"), ("pesq_wb", "PESQ-WB"), ("stoi", "STOI"),
                  ("cut_segments_pct", "Voix coupée (%)"), ("spectral_deviation_db", "Écart spectral (dB)"),
                  ("residual_re_speech_db", "Bruit résiduel / voix (dB)"), ("hiss_dbfs", "Souffle (dBFS)"),
                  ("clicks_per_min", "Clics/min"), ("pops_per_min", "Pops/min")]


def fidelity_page(data: Path, out: Path, versions: list[tuple[str, str, str]]) -> None:
    """Iteration 2's page: reference first, then the noisy input, then `versions`
    ((suite, variant, label) in order); every scene is a fidelity scene."""
    (out / "audio").mkdir(parents=True, exist_ok=True)
    signals = bench.Signals(data)
    latencies = json.loads((data / "scores" / "latency.json").read_text())
    jobs, scores = {}, {}
    for suite, variants in [("fidelity", bench.FIDELITY), ("fidelity_b", bench.FIDELITY_B),
                            ("fidelity_c", bench.FIDELITY_C)]:
        jobs.update({job.id: job for job in bench.fidelity_jobs(signals, suite, variants)})
        path = data / "scores" / f"{suite}.json"
        if path.exists():
            scores.update({entry["id"]: entry for entry in json.loads(path.read_text())})
    sections = []
    for condition, title in FIDELITY_SCENES:
        first = jobs[f"fidelity/{condition}/product"]
        players, rows = [], []
        entries = [("clean", "clean", "Référence propre"), ("input", "input", "Entrée bruitée")] + versions
        for suite, version, label in entries:
            if version == "clean":
                signal = bench.read_f32(first.reference)
            elif version == "input":
                signal = bench.read_f32(first.microphone)
            else:
                job = jobs[f"{suite}/{condition}/{version}"]
                if job.variant_json["codec"] is not None:
                    received = bench.read_f32(data / "outputs" / f"{job.id}.received.f32")
                    reference = bench.read_f32(first.reference)
                    _, lag = metrics.align(reference, received)
                    signal = received[lag:]
                else:
                    signal = bench.read_f32(data / "outputs" / f"{job.id}.processed.f32")
                    signal = signal[latencies[bench.latency_key(job)]:]
                score = scores.get(job.id)
                if score:
                    rows.append((label, [score.get(key, math.nan) for key, _ in FIDELITY_SHOWN]))
            file_name = f"{condition}__{suite}__{version}.wav"
            export(signal, out / "audio" / file_name)
            players.append((version if version in ("clean", "input") else f"{suite}:{version}", label,
                            f"audio/{file_name}"))
        sections.append(render_group(title, players, rows, FIDELITY_SHOWN))
    page = PAGE.replace("{{GROUPS}}", "\n".join(sections)).replace(
        "Chiffres : PESQ-WB et STOI contre la référence propre (ou contre l'envoyé pour le réseau et Opus),\n"
        "DNSMOS P.835 (SIG voix, BAK fond, OVRL global, sur 5).",
        "Chiffres contre la référence propre : SDR hors phase (cohérence), PESQ-WB, STOI, part de la voix "
        "atténuée de plus de 6 dB, écart du spectre moyen par octave ; puis le bruit qui reste.")
    (out / "index.html").write_text(page, encoding="utf-8")
    print(out / "index.html")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--data", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--recommended", default=None, help="a denoise variant to mark as recommended")
    parser.add_argument("--fidelity", default=None,
                        help="iteration 2 page: 'suite:variant=label;...' in the order to show")
    arguments = parser.parse_args()
    if arguments.fidelity:
        versions = []
        for item in arguments.fidelity.split(";"):
            key, label = item.split("=", 1)
            suite, variant = key.split(":", 1)
            versions.append((suite, variant, label))
        fidelity_page(arguments.data.resolve(), arguments.out.resolve(), versions)
        return
    data, out = arguments.data.resolve(), arguments.out.resolve()
    (out / "audio").mkdir(parents=True, exist_ok=True)
    signals = bench.Signals(data)
    latencies = json.loads((data / "scores" / "latency.json").read_text())
    scores = {}
    for suite in {group[0] for group in GROUPS}:
        path = data / "scores" / f"{suite}.json"
        if path.exists():
            scores.update({entry["id"]: entry for entry in json.loads(path.read_text())})
    jobs = {}
    for builder in [lambda: bench.denoise_suite(signals, list(bench.CHAINS)), lambda: bench.gate_suite(signals),
                    lambda: bench.levels_suite(signals), lambda: bench.network_suite(signals),
                    lambda: bench.codec_suite(signals)]:
        jobs.update({job.id: job for job in builder()})
    sections = []
    for suite, condition, title, versions in GROUPS:
        versions = versions or DENOISE_VERSIONS
        # Holes only mean something against what was sent (network, codec).
        shown = SHOWN if suite in ("network", "codec") else [m for m in SHOWN if m[0] != "dropouts_per_min"]
        players, rows = [], []
        reference = None
        for version in versions:
            job = next((j for j in jobs.values() if j.suite == suite and j.condition == condition), None)
            if job is None:
                continue
            if version == "clean":
                signal = bench.read_f32(job.reference)
            elif version == "input":
                signal = bench.read_f32(job.microphone)
            elif version == "sent":
                product = jobs[f"{suite}/{condition}/product"]
                signal = bench.read_f32(data / "outputs" / f"{product.id}.processed.f32")
                signal = signal[latencies[bench.latency_key(product)]:]
                reference = signal
            else:
                job = jobs.get(f"{suite}/{condition}/{version}")
                if job is None:
                    continue
                if job.variant_json["codec"] is not None:
                    received = bench.read_f32(data / "outputs" / f"{job.id}.received.f32")
                    sent = bench.read_f32(data / "outputs" / f"{job.id}.processed.f32")
                    _, lag = metrics.align(sent, received)
                    signal = received[lag + latencies.get(bench.latency_key(job), 0):]
                else:
                    output = data / "outputs" / f"{job.id}.processed.f32"
                    if not output.exists():
                        continue
                    signal = bench.read_f32(output)[latencies[bench.latency_key(job)]:]
            file_name = f"{suite}__{condition}__{version}.wav"
            export(signal, out / "audio" / file_name)
            label = LABELS.get(version, version)
            if version == arguments.recommended:
                label += " (recommandé)"
            players.append((version, label, f"audio/{file_name}"))
            score = scores.get(f"{suite}/{condition}/{version}") if version not in ("clean", "sent") else None
            if score:
                rows.append((label, [score.get(key, math.nan) for key, _ in shown]))
        sections.append(render_group(title, players, rows, shown))
    page = PAGE.replace("{{GROUPS}}", "\n".join(sections))
    (out / "index.html").write_text(page, encoding="utf-8")
    print(out / "index.html")


def render_group(title: str, players: list[tuple[str, str, str]], rows: list[tuple[str, list[float]]],
                 shown: list[tuple[str, str]]) -> str:
    buttons = "\n".join(
        f'<button type="button" class="version" data-src="{html.escape(src)}" data-name="{html.escape(label)}"'
        f' data-fixed="{str(version in ("clean", "input", "sent")).lower()}">{html.escape(label)}</button>'
        for version, label, src in players)
    header = "".join(f"<th>{html.escape(name)}</th>" for _, name in shown)
    body = "\n".join(
        "<tr><th scope=\"row\" class=\"name\">" + html.escape(label) + "</th>"
        + "".join(f"<td>{'—' if (isinstance(v, float) and math.isnan(v)) else f'{v:.2f}'}</td>" for v in values)
        + "</tr>" for label, values in rows)
    return f"""<section class="group">
<h2>{html.escape(title)}</h2>
<div class="transport"><button type="button" class="play" aria-label="Lecture">▶</button>
<input type="range" class="seek" min="0" max="1000" value="0" aria-label="Position"><span class="time">0,0 s</span></div>
<div class="versions">{buttons}</div>
<p class="reveal-line"><button type="button" class="reveal">Révéler les noms</button></p>
<div class="table-wrap"><table><thead><tr><th>Version</th>{header}</tr></thead><tbody>{body}</tbody></table></div>
</section>"""


PAGE = """<!doctype html>
<html lang="fr">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Banc voix Mellow</title>
<style>
:root { --bg: #f7f5f2; --surface: #ffffff; --text: #1d1b19; --muted: #6b655e; --line: #e2ddd6;
  --accent: #b4532a; --accent-text: #ffffff; --chip: #efebe5; }
@media (prefers-color-scheme: dark) {
  :root { --bg: #161412; --surface: #201d1a; --text: #ece7e1; --muted: #a39b91; --line: #37322c;
    --accent: #e08a5f; --accent-text: #1a1310; --chip: #2b2723; }
}
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--text);
  font: 15px/1.5 system-ui, -apple-system, "Segoe UI", sans-serif; }
main { max-width: 1100px; margin: 0 auto; padding: 24px 16px 64px; }
h1 { font-size: 1.6rem; margin: 0 0 4px; }
.lede { color: var(--muted); margin: 0 0 20px; max-width: 70ch; }
.options { display: flex; gap: 16px; align-items: center; flex-wrap: wrap; margin-bottom: 24px; }
.group { background: var(--surface); border: 1px solid var(--line); border-radius: 12px; padding: 16px;
  margin-bottom: 20px; }
.group h2 { font-size: 1.1rem; margin: 0 0 12px; }
.transport { display: flex; align-items: center; gap: 12px; margin-bottom: 12px; }
.seek { flex: 1; accent-color: var(--accent); }
.time { font-variant-numeric: tabular-nums; color: var(--muted); min-width: 5ch; }
button { font: inherit; color: var(--text); background: var(--chip); border: 1px solid var(--line);
  border-radius: 8px; padding: 10px 14px; min-height: 44px; cursor: pointer; }
button:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.play { width: 48px; }
.versions { display: flex; flex-wrap: wrap; gap: 8px; }
.version[aria-pressed="true"] { background: var(--accent); color: var(--accent-text); border-color: var(--accent); }
.reveal-line { margin: 10px 0 0; display: none; }
body.blind .reveal-line { display: block; }
.table-wrap { overflow-x: auto; margin-top: 14px; }
table { border-collapse: collapse; width: 100%; font-variant-numeric: tabular-nums; font-size: 0.9rem; }
th, td { text-align: right; padding: 6px 8px; border-bottom: 1px solid var(--line); white-space: nowrap; }
th.name, thead th:first-child { text-align: left; }
thead th { color: var(--muted); font-weight: 600; }
body.blind table { filter: blur(6px); }
body.blind .group.revealed table { filter: none; }
footer { color: var(--muted); font-size: 0.85rem; margin-top: 24px; }
</style>
</head>
<body>
<main>
<h1>Banc voix Mellow</h1>
<p class="lede">Chaque groupe joue la même phrase ; les versions ont toutes la même sonie (−26 LUFS) et sont
alignées dans le temps : changez de version pendant la lecture, la position est gardée. Casque conseillé.</p>
<div class="options">
<label><input type="checkbox" id="blind"> Écoute en aveugle (ordre mélangé, noms et chiffres cachés)</label>
</div>
{{GROUPS}}
<footer>Chiffres : PESQ-WB et STOI contre la référence propre (ou contre l'envoyé pour le réseau et Opus),
DNSMOS P.835 (SIG voix, BAK fond, OVRL global, sur 5). Méthode : docs/voice-quality-bench.md.</footer>
</main>
<script>
(() => {
  const groups = [...document.querySelectorAll('.group')];
  let playing = null;
  for (const group of groups) {
    const buttons = [...group.querySelectorAll('.version')];
    const audios = buttons.map((button) => { const a = new Audio(button.dataset.src); a.preload = 'auto'; return a; });
    const play = group.querySelector('.play'), seek = group.querySelector('.seek'), time = group.querySelector('.time');
    let current = 0;
    const select = (index) => {
      const previous = audios[current], next = audios[index];
      const wasPlaying = !previous.paused;
      next.currentTime = previous.currentTime;
      if (index !== current) previous.pause();
      current = index;
      buttons.forEach((b, i) => b.setAttribute('aria-pressed', String(i === index)));
      if (wasPlaying) next.play();
    };
    buttons.forEach((button, index) => button.addEventListener('click', () => select(index)));
    select(0);
    play.addEventListener('click', () => {
      const audio = audios[current];
      if (audio.paused) {
        if (playing && playing !== group) playing.querySelector('.play').dispatchEvent(new Event('stop'));
        audio.play(); playing = group; play.textContent = '❚❚';
      } else { audio.pause(); play.textContent = '▶'; }
    });
    play.addEventListener('stop', () => { audios[current].pause(); play.textContent = '▶'; });
    audios.forEach((audio) => {
      audio.addEventListener('timeupdate', () => {
        if (audio !== audios[current]) return;
        seek.value = String(Math.round(1000 * audio.currentTime / (audio.duration || 1)));
        time.textContent = audio.currentTime.toFixed(1).replace('.', ',') + ' s';
      });
      audio.addEventListener('ended', () => { play.textContent = '▶'; });
    });
    seek.addEventListener('input', () => {
      const audio = audios[current];
      audio.currentTime = (Number(seek.value) / 1000) * (audio.duration || 0);
    });
    group.querySelector('.reveal').addEventListener('click', () => {
      group.classList.add('revealed');
      buttons.forEach((b) => { b.textContent = b.dataset.name; });
    });
    group._shuffle = (blind) => {
      const container = group.querySelector('.versions');
      const movable = buttons.filter((b) => b.dataset.fixed !== 'true');
      if (blind) {
        for (let i = movable.length - 1; i > 0; i--) {
          const j = Math.floor(Math.random() * (i + 1)); [movable[i], movable[j]] = [movable[j], movable[i]];
        }
        movable.forEach((b, i) => { b.textContent = 'Version ' + String.fromCharCode(65 + i); container.appendChild(b); });
      } else {
        group.classList.remove('revealed');
        buttons.forEach((b) => { b.textContent = b.dataset.name; container.appendChild(b); });
      }
    };
  }
  document.getElementById('blind').addEventListener('change', (event) => {
    document.body.classList.toggle('blind', event.target.checked);
    groups.forEach((g) => g._shuffle(event.target.checked));
  });
})();
</script>
</body>
</html>
"""


if __name__ == "__main__":
    main()
