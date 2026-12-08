"""Downloads the voice bench's corpus and turns it into 48 kHz mono sources.

Every file is fetched from a pinned URL (or a pinned byte range of one, or one member of a
remote zip read through HTTP ranges) and checked against a pinned SHA-256 before use. Nothing
here is committed: the data directory lives outside the repository. Downloaded files are
untrusted data: they are only ever read as audio by ffmpeg and soundfile, never executed.

    uv run python -I corpus.py --data <dir>
"""

from __future__ import annotations

import argparse
import hashlib
import io
import ssl
import subprocess
import sys
import time
import urllib.error
import urllib.request
import zipfile
from dataclasses import dataclass
from pathlib import Path

import numpy as np
import soundfile

USER_AGENT = "mellow-voice-bench/0.1 (offline audio evaluation)"
SAMPLE_RATE = 48_000
# Certificates are still verified; Python 3.13's extra RFC 5280 strictness rejects archive.org's
# chain, which browsers and curl accept. Every file is checked against its SHA-256 anyway.
TLS = ssl.create_default_context()
TLS.verify_flags &= ~ssl.VERIFY_X509_STRICT


@dataclass(frozen=True)
class Source:
    name: str
    url: str
    sha256: str
    licence: str
    credit: str
    # "file": whole file; "range": the first `byte_count` bytes; "zip": `member` of a remote zip.
    fetch: str = "file"
    byte_count: int = 0
    member: str = ""
    # Seconds kept from the decoded audio.
    start: float = 0.0
    duration: float = 0.0


SPEECH_SECONDS = 24.0

SOURCES = [
    # Clean speech.
    Source("en_male", "https://github.com/facebookresearch/ears_dataset/releases/download/dataset/p007.zip",
           "38dc34740b918c1e614eedcd53f7d0e0c87c3a66bc795674250af1aec03db761", "CC BY-NC 4.0",
           "EARS dataset (Richter et al., 2024), speaker p007, emo_neutral_freeform",
           fetch="zip", member="p007/emo_neutral_freeform.wav", start=0.5, duration=SPEECH_SECONDS),
    Source("en_female", "https://github.com/facebookresearch/ears_dataset/releases/download/dataset/p002.zip",
           "f30503ae90aa7fa8f66f3043a1d0f9aca5076e6dd677ffc083c690b1d654613f", "CC BY-NC 4.0", "EARS dataset, speaker p002, emo_neutral_freeform",
           fetch="zip", member="p002/emo_neutral_freeform.wav", start=0.5, duration=SPEECH_SECONDS),
    Source("en_male_loud", "https://github.com/facebookresearch/ears_dataset/releases/download/dataset/p007.zip",
           "ad384ffa684296ba48d550f3f97625f66a2dfb4a409639837ce80d34a22ff3e4", "CC BY-NC 4.0", "EARS dataset, speaker p007, emo_anger_freeform",
           fetch="zip", member="p007/emo_anger_freeform.wav", start=0.5, duration=SPEECH_SECONDS),
    Source("en_female_loud", "https://github.com/facebookresearch/ears_dataset/releases/download/dataset/p002.zip",
           "d9dab37f7890f9509d98e8fd06b737ba9592dfe1cca93f50711c8b85a2b2535b", "CC BY-NC 4.0", "EARS dataset, speaker p002, emo_anger_freeform",
           fetch="zip", member="p002/emo_anger_freeform.wav", start=0.5, duration=SPEECH_SECONDS),
    Source("fr_female",
           "https://huggingface.co/datasets/Aviv-anthonnyolime/SIWIS_French_Speech_Synthesis_Database/resolve/"
           "ef0d470f0f157682bd5d6da8ac829b67d01c52ae/wavs/part4/chap_full.wav",
           "5e9985a1724d418fd78641eb678103313dae75c7379e0a5eb3468ca86565ee49", "CC BY 4.0", "SIWIS French Speech Synthesis Database (Honnet et al., 2017), part 4",
           fetch="range", byte_count=4_000_000, start=2.0, duration=SPEECH_SECONDS),
    Source("fr_male", "https://archive.org/download/lupincontresholmes_1311_librivox/lupincontresholmes_01_leblanc.mp3",
           "3344cab5da11b7e0c450bd924948795cdb506c65186e7b21d7d3c741b84637ef", "Public domain", "LibriVox, Arsene Lupin contre Herlock Sholmes, chapter 1",
           fetch="range", byte_count=3_000_000, start=40.0, duration=SPEECH_SECONDS),
    # Noise.
    Source("fan", "https://upload.wikimedia.org/wikipedia/commons/0/08/Fan_%28Gravity_Sound%29.wav",
           "0710f0d6fcaa7abef3ea2a697ecbae0c0e6703fc0f3998eb1d7e002b5db5c946", "CC BY 4.0", "Gravity Sound, Fan (Wikimedia Commons)", duration=30.0),
    Source("keyboard",
           "https://upload.wikimedia.org/wikipedia/commons/2/27/Typing_on_Keychron_V1_Ultra_%28Red_Linear_Switch%29.wav",
           "85947c590e3831cf835609c11ceddce64dd5acd34eda08d24714c0bcc054ae4d", "CC BY 4.0", "C40115, Typing on Keychron V1 Ultra (Wikimedia Commons)", duration=30.0),
    Source("mouse_click", "https://upload.wikimedia.org/wikipedia/commons/a/ac/Computer_Mouse_Click.wav",
           "37f45ec5b02166f951bd73a28a4a27486d6cc727a09b8a3c1aac82d6ce0583d9", "CC0", "FlowgerWikiCommons, Computer Mouse Click (Wikimedia Commons)", duration=0.0),
    Source("street", "https://upload.wikimedia.org/wikipedia/commons/8/8c/Urban_Street_on_a_Rainy_Afternoon.flac",
           "f4c52e574881aafd8d38f9fecb16d4a3a6d12ecd3966b9bff9e91012721c55d5", "CC0", "Extemporalist, Urban Street on a Rainy Afternoon (Wikimedia Commons)",
           fetch="range", byte_count=14_000_000, start=5.0, duration=30.0),
    Source("children",
           "https://upload.wikimedia.org/wikipedia/commons/6/62/209901_foongaz_city-playground-boxhagenerplatz-berlin.wav",
           "e173e735113fb78d21f9c9d58b72baf933ba6fcb0c6f20809ae7c2d8224da03a", "CC0", "foongaz, city playground Boxhagener Platz Berlin (Wikimedia Commons)", start=5.0, duration=30.0),
    Source("dog", "https://upload.wikimedia.org/wikipedia/commons/e/e0/Seis_perros_ladrando.wav",
           "936a4378318dc57050df9af8399be0207d124bc54945fb1c726e03db6e309a38", "CC BY-SA 4.0", "Luis Alvaz, Seis perros ladrando (Wikimedia Commons)", duration=30.0),
    Source("babble", "https://upload.wikimedia.org/wikipedia/commons/5/5f/211146_unfa_another-crowd.flac",
           "dd5545d714e11fa21b7d37d3dbc7d4b57efc03a295ea6ffd6f2d216cfe9aa758", "CC0", "unfa, another crowd (Wikimedia Commons)", start=2.0, duration=30.0),
    # DNSMOS P.835 and P.808 models (microsoft/DNS-Challenge, CC BY 4.0).
    Source("dnsmos_sig_bak_ovr",
           "https://raw.githubusercontent.com/microsoft/DNS-Challenge/6412bc5834c9f18af841c21eb5c5717599258dcc/DNSMOS/DNSMOS/sig_bak_ovr.onnx",
           "269fbebdb513aa23cddfbb593542ecc540284a91849ac50516870e1ac78f6edd", "CC BY 4.0", "Microsoft DNS Challenge, DNSMOS P.835 model"),
    Source("dnsmos_p808",
           "https://raw.githubusercontent.com/microsoft/DNS-Challenge/6412bc5834c9f18af841c21eb5c5717599258dcc/DNSMOS/DNSMOS/model_v8.onnx",
           "9246480c58567bc6affd4200938e77eef49468c8bc7ed3776d109c07456f6e91", "CC BY 4.0", "Microsoft DNS Challenge, DNSMOS P.808 model"),
]


class HttpRangeFile(io.RawIOBase):
    """A remote file read through HTTP range requests, so one zip member can be fetched alone."""

    def __init__(self, url: str) -> None:
        self.position = 0
        request = urllib.request.Request(url, headers={"Range": "bytes=0-0", "User-Agent": USER_AGENT})
        with urllib.request.urlopen(request, timeout=60, context=TLS) as response:
            self.url = response.geturl()
            self.size = int(response.headers["Content-Range"].rsplit("/", 1)[1])

    def seekable(self) -> bool:
        return True

    def readable(self) -> bool:
        return True

    def tell(self) -> int:
        return self.position

    def seek(self, offset: int, whence: int = 0) -> int:
        self.position = {0: offset, 1: self.position + offset, 2: self.size + offset}[whence]
        return self.position

    def readinto(self, buffer) -> int:
        if self.position >= self.size or len(buffer) == 0:
            return 0
        end = min(self.size, self.position + len(buffer)) - 1
        request = urllib.request.Request(
            self.url, headers={"Range": f"bytes={self.position}-{end}", "User-Agent": USER_AGENT})
        with urllib.request.urlopen(request, timeout=120, context=TLS) as response:
            data = response.read()
        buffer[: len(data)] = data
        self.position += len(data)
        return len(data)


def fetch_bytes(source: Source) -> bytes:
    """Wikimedia answers 429 to quick successive downloads: wait and retry a few times."""
    for attempt in range(6):
        try:
            return fetch_bytes_once(source)
        except urllib.error.HTTPError as error:
            if error.code != 429 or attempt == 5:
                raise
            time.sleep(20 * (attempt + 1))
    raise AssertionError("unreachable")


def fetch_bytes_once(source: Source) -> bytes:
    if source.fetch == "zip":
        with zipfile.ZipFile(io.BufferedReader(HttpRangeFile(source.url), 1 << 20)) as archive:
            return archive.read(source.member)
    headers = {"User-Agent": USER_AGENT}
    if source.fetch == "range":
        headers["Range"] = f"bytes=0-{source.byte_count - 1}"
    request = urllib.request.Request(source.url, headers=headers)
    with urllib.request.urlopen(request, timeout=300, context=TLS) as response:
        return response.read()


def download(source: Source, downloads: Path, is_pinning: bool) -> Path:
    suffix = Path(source.member or source.url.split("?")[0]).suffix
    path = downloads / f"{source.name}{suffix}"
    if not path.exists():
        print(f"downloading {source.name}", file=sys.stderr)
        path.write_bytes(fetch_bytes(source))
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    if digest != source.sha256:
        if not is_pinning:
            path.unlink()
            raise SystemExit(f"{source.name}: sha256 {digest} does not match the pinned {source.sha256}")
        print(f'{source.name}: "{digest}"')
    return path


def decode(path: Path, start: float, duration: float) -> np.ndarray:
    """ffmpeg decodes anything (WAV, FLAC, MP3, truncated ones too) to 48 kHz mono float."""
    command = ["ffmpeg", "-v", "error", "-nostdin", "-ss", str(start), "-i", str(path)]
    if duration > 0:
        command += ["-t", str(duration)]
    command += ["-ac", "1", "-ar", str(SAMPLE_RATE), "-f", "f32le", "-"]
    result = subprocess.run(command, capture_output=True, check=False)
    samples = np.frombuffer(result.stdout, dtype="<f4")
    if samples.size == 0:
        raise SystemExit(f"{path.name}: ffmpeg decoded nothing: {result.stderr.decode(errors='replace')[:400]}")
    return samples.astype(np.float64)


def mouse_clicks(click: np.ndarray, seconds: float, seed: int = 11) -> np.ndarray:
    """A train of the one recorded click, at irregular intervals (0.15 to 1.2 s), as clicking does."""
    random = np.random.default_rng(seed)
    output = np.zeros(int(seconds * SAMPLE_RATE))
    position = int(0.3 * SAMPLE_RATE)
    while position + click.size < output.size:
        output[position: position + click.size] += click * random.uniform(0.6, 1.0)
        position += int(random.uniform(0.15, 1.2) * SAMPLE_RATE)
    return output


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--data", type=Path, required=True, help="data directory, outside the repository")
    parser.add_argument("--pin", action="store_true", help="print hashes instead of refusing mismatches")
    arguments = parser.parse_args()
    downloads = arguments.data / "downloads"
    sources = arguments.data / "sources"
    downloads.mkdir(parents=True, exist_ok=True)
    sources.mkdir(parents=True, exist_ok=True)
    for source in SOURCES:
        path = download(source, downloads, arguments.pin)
        if source.name.startswith("dnsmos"):
            continue
        output = sources / f"{source.name}.wav"
        if output.exists():
            continue
        samples = decode(path, source.start, source.duration)
        if source.name == "mouse_click":
            peak = np.argmax(np.abs(samples))
            samples = mouse_clicks(samples[max(0, peak - 480): peak + 4_800], 30.0)
        soundfile.write(output, samples.astype(np.float32), SAMPLE_RATE, subtype="FLOAT")
        print(f"{source.name}: {samples.size / SAMPLE_RATE:.1f} s", file=sys.stderr)


if __name__ == "__main__":
    main()
