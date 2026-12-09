# Media performance benches

Reproducible measures of voice and video: the desktop engine's own code offline, other codecs on
the same pictures, and a real call between headless browsers. Results and their reading:
[`docs/performance/2026-12/media.md`](../../../docs/performance/2026-12/media.md).

Nothing here touches a production instance: `web_call.mjs` refuses any instance that is not on
`127.0.0.1` or `localhost`. Run time measures on a quiet machine, five times, and keep the median.

## Windows build environment

```bash
export PATH="/c/msys64/usr/bin:/c/Users/<you>/AppData/Local/bin/NASM:/c/Users/<you>/AppData/Local/bin/yasm:$PATH"  # dev/winenv.sh
export CARGO_TARGET_DIR=<a target directory of your own>
```

## 1. Video: the engine's VP8 (`video_codec_bench`)

`crates/mellow-media/examples/video_codec_bench.rs`, behind the `video-lab` feature (which exposes
`mellow_media::video_lab`: the engine's `SimulcastEncoder`, `Vp8Decoder` and picture conversions
with the settings a call uses; the desktop never enables it).

```bash
cargo build -p mellow-media --release --features video-lab --example video_codec_bench
B=$CARGO_TARGET_DIR/release/examples/video_codec_bench   # .exe on Windows

# Three simulcast layers as a call encodes them; JSON on standard output.
$B vp8 --scene screen-text-scroll   --size 1920x1080 --kind screen-1080 --frames 150
$B vp8 --scene screen-static-cursor --size 2560x1440 --kind screen-1440 --frames 150
$B vp8 --scene screen-video-window  --size 1920x1080 --kind screen-1080 --frames 150
$B vp8 --scene camera-synthetic     --size 1280x720  --kind camera      --frames 150
$B vp8 --y4m FourPeople_1280x720_60.y4m --y4m-step 2 --kind camera --frames 150
#   --layers h          only the top layer (q, l, h: any subset)
#   --warmup 60         leave the first two seconds out of the quality figures
#   --ssimulacra2-every 15   SSIMULACRA2 on one picture in 15 (PSNR on every picture)

# Engine-converted pictures for other encoders, and a scorer for what they decoded.
$B generate --scene screen-text-scroll --size 1920x1080 --frames 150 > text.y4m
ffmpeg -i text.mkv -f yuv4mpegpipe -pix_fmt yuv420p - | $B score --y4m text.y4m --frames 150 --distorted -
```

Reported: encode wall time per picture (p50, p95, max) and CPU time of the whole process per
picture (every libvpx thread; Windows counts it in scheduler ticks, so read the mean over many
pictures), BGRA to I420 and NV12 to I420 conversion, I420 to BGRA for display, and per layer: kbit/s
sent against asked, worst second, keyframe sizes (the first one and one asked mid-run), dropped
pictures, decode time (the receiver's two libvpx threads), luma PSNR and SSIMULACRA2 against the
engine's own shrunk picture, counting what a watcher sees when a picture was dropped.

**Scenes** are generated, deterministic, no file in the repository: `screen-text-scroll` (a light
page of 1-pixel-stroke pseudo-text scrolling 180 px/s), `screen-static-cursor` (a dark code page,
a pointer moving and one glyph typed every 100 ms), `screen-video-window` (the code page with a
16:9 "video" over two fifths of its width: drifting colour fields, a moving textured shape,
grain), `camera-synthetic` (the same natural-looking content full frame). The synthetic text has
exact colours without anti-aliasing: screen-content tools (palettes, intra block copy) love it
more than real text. For a real camera, Xiph's *FourPeople* (video conferencing, 1280 x 720,
60 fps, 830 MB): `curl -O https://media.xiph.org/video/derf/y4m/FourPeople_1280x720_60.y4m`
outside the repository, read with `--y4m-step 2` (30 fps).

## 2. Other codecs on the same pictures (`codec_compare.py`)

FFmpeg (a "full" build with libvpx, libvpx-vp9, libaom, SVT-AV1, x264, AMF and Media Foundation;
on Windows `winget install Gyan.FFmpeg`) runs each encoder in a real-time, constant-rate mode at the
engine's rate and at fractions of it; the bench scores every result.

```bash
python -I tools/perf/media/codec_compare.py --bench $B --work /tmp/codecs --sources <dir of FourPeople> \
    --rates 1,0.75,0.5 [--warmup 60] [--only camera-fourpeople,screen-static-cursor-1080] \
    [--codecs vp8-engine,vp8-ffmpeg,vp9,av1-aom,av1-svt,av1-amf,h264-amf,h264-mf,h264-x264] > results.jsonl
python -I tools/perf/media/codec_report.py results.jsonl > codecs.md
```

Encode CPU comes from FFmpeg's `-benchmark` (user + system, including reading y4m), decode CPU
from `ffmpeg -threads 2 -i <stream> -f null -` and with `-hwaccel d3d11va`. Hardware encoders
report CPU only, not GPU time.

## 3. Voice: Opus and the processing chain (`opus_cost_bench`)

```bash
cargo run -p mellow-media --release --example opus_cost_bench                       # Opus only
cargo run -p mellow-media --release --features voice-lab --example opus_cost_bench  # + chain, loss
```

A seeded speech-like signal (60 s) through the desktop encoder's settings (`codec.rs`: VoIP, FEC
for 10 % loss, no DTX, 64 kbit/s) with complexity default / 9 / 10, 10 or 20 ms packets, FEC on or
off: encode and decode µs (p50, p95, p99), concealment and FEC recovery µs, payload kbit/s, the
Opus mode of each packet (SILK, hybrid, CELT) and the look-ahead. With `voice-lab` (which
compiles libopus with its neural features, so its Opus figures differ slightly: use the plain
build for those): the processing chain per 10 ms with and without each stage, and the receive
side under 0, 5, 10, 20 % random loss with 0, 20, 60 ms of jitter (latency by envelope
correlation after 20 s). Speech-quality scores under loss need real voices: see
`docs/voice-quality-bench.md` and `tools/voice-bench/`.

## 4. A real call on the web client (`web_call.mjs`)

Node 22 or later, no dependency. Needs a local test instance (registration open, voice on, see
`docs/development-notes.md`, "Developing on Windows with a WSL test instance") and the dev server:

```bash
cd web && npm ci && MELLOW_DEV_INSTANCE=http://127.0.0.1:8080 npm run dev   # port 5173 (fixed by vite.config.ts)
node tools/perf/media/web_call.mjs \
    --chrome "$LOCALAPPDATA/ms-playwright/chromium_headless_shell-1200/chrome-headless-shell-win64/chrome-headless-shell.exe" \
    --participants 2 --steady 10 --out /tmp/call [--video camera.y4m]
```

It registers N accounts, a server and a voice channel through the REST API, opens N isolated
contexts of one headless Chromium (fake microphone, camera and screen; `--video` feeds the camera
from a y4m file), signs each in with a session cookie, then: everyone joins one after another;
the first shares a screen and the others watch it; the second turns a camera on. Reported in
`web-call.json` (and on standard output): per join, the times from the click to the microphone,
the peer connection, ICE and DTLS connected and the first audio packet received (the first
person's waits for the second); for the share, a timeline after the click (capture granted, each
layer's first encoded picture, the server's `VOICE_VIDEO_LAYERS`, the sender's bandwidth
estimate, each watcher's first packet, first picture and each picture size reached); for each
phase (voice only, screen, screen and camera), `getStats` over `--steady` seconds per stream
(kbit/s, audio jitter buffer delay and target, concealment, loss, video size, fps, encode and
decode ms per picture, encoder and decoder, quality limitation) and the browser's CPU by process
type (`SystemInfo.getProcessInfo`). Gateway frames are recorded by name only, with the layer list
of `VOICE_VIDEO_LAYERS`. Headless Chromium's fake screen is a simple 1920 x 1080 animation at
20 fps: the call measures timing and plumbing, the offline bench measures screen quality.
