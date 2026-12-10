# Voice and video: reference measures (December 2026)

Phase 1 of the "total performance" iteration: measure, change nothing. This covers the desktop
engine's video (VP8 simulcast) and voice (processing, Opus, jitter buffer), other codecs on the
same pictures, and real calls between web clients. Every figure says how to get it again; the
benches and their commands are in [`tools/perf/media/README.md`](../../../tools/perf/media/README.md).

## Method and environment

- **Machine**: Windows 11, Ryzen 7 9800X3D (8 cores, 16 threads), 32 GB, Radeon RX 9070 XT
  (Adrenalin, AMF), release builds of `mellow-media` at `77a3aef2` (libvpx 1.17.0 built by
  `build.rs` with MSVC and yasm, libopus 1.6.1 from `opusic-sys`). FFmpeg 9.0.2 "full" (Gyan).
  Headless Chromium: Playwright's `chrome-headless-shell` 1200. Test instance: the shared WSL
  instance (`0.60.0`, release, `127.0.0.1:8080`, `[voice] public_address` unset,
  `hostAddressLoopback=true`).
- **Load**: other agents compiled in parallel for most of the session (the processor sat at
  100 % for the first hour). Time figures in the reference table were taken later at 15 to 35 %
  background load, five runs each (median, range in brackets); quality and byte figures do not
  depend on load. Where a figure was taken loaded it says "(loaded)".
- **Desktop engine, offline**: `video_codec_bench` drives the engine's own `SimulcastEncoder`,
  `Vp8Decoder` and conversions through the new `video-lab` feature (`mellow_media::video_lab`,
  never enabled by the desktop); `opus_cost_bench` drives Opus with `codec.rs`'s settings and,
  with `voice-lab`, the engine's processing chain and receive side (`mellow_media::lab`).
- **Sequences**: generated in BGRA as a capture hands them over (text scrolling 180 px/s on a light
  page, a still dark code page with a moving pointer and typing, the code page with a 16:9 video
  region, and a natural-looking full frame), plus Xiph's *FourPeople* (a real video call, 720p,
  taken at 30 fps). 150 pictures (5 s) for the first comparison, 300 pictures with the first 90
  not scored for the steady state. Quality: luma PSNR on every picture and SSIMULACRA2 on one in
  15, both against the encoder's own input (the engine's shrunk picture for lower layers), with
  the picture a watcher actually sees when one was dropped. SSIMULACRA2 reads 90 "visually
  lossless", 70 "high", 50 "medium", 30 "low".
- **Caveat on the synthetic screens**: their text has exact colours without anti-aliasing, which
  screen-content tools (AV1 palettes and intra block copy, H.264 encoders' flat-block skipping)
  exploit better than real text. Rank codecs on them, do not quote their absolute savings as what
  a real desktop gets.
- **Real calls**: `web_call.mjs` runs 2 then 4 isolated contexts of one headless Chromium through
  the dev server (port 5173), joins, shares a screen, turns a camera on and reads `getStats`.
  The desktop client was not measured in a call (see "Not measured").

## Reference table

### Video, desktop engine (VP8, libvpx 1.17.0, Chrome's real-time settings)

Per picture, five runs, 150 pictures; "all layers" is the three simulcast layers as a call starts
(`q`, `l`, `h`), "top" the `h` layer alone (the others paused by the server).

| Source | Measure | All layers | Top only | Command |
|---|---|---|---|---|
| Camera 720p (FourPeople) | encode wall p50 / p95 ms | 3.86 (3.86-3.93) / 4.64 | 2.08 / 2.54 | `vp8 --y4m people.y4m --kind camera` |
| | encode CPU ms (all threads) | 5.83 (5.52-7.19) | 4.38 | |
| | decode `h` p50 / p95 ms (2 threads) | 0.59 / 0.81 | | |
| | sent kbit/s q / l / h (asked 150 / 500 / 1 500) | 146 / 489 / 1 466 | | |
| | keyframes q / l / h kB (first, mid-run) | 4, 3 / 9, 8 / 19, 16 | | |
| Screen 1080p, video window | encode wall p50 / p95 ms | 6.78 / 7.97 | 3.49 / 4.43 | `vp8 --scene screen-video-window --size 1920x1080 --kind screen-1080` |
| | encode CPU ms | 14.38 (11.77-15.21) | 10.52 | |
| | decode `h` p50 / p95 ms | 1.83 / 2.44 | 1.31 / 1.77 | |
| | keyframe `h` kB (first, mid) · worst second `h` kB | 329, 244 · 1 129 | | |
| Screen 1080p, text scroll | encode wall p50 / p95 ms | 7.23 / 9.21 | 3.19 / 5.02 | `--scene screen-text-scroll` |
| | encode CPU ms | 14.69 (12.60-16.67) | 8.75 (4.38-13.23) | |
| | keyframe `h` kB · worst second `h` kB | 409, 305 · 920 | | |
| Screen 1440p, text scroll | encode wall p50 / p95 ms | 11.88 / 15.34 | 6.19 / 9.62 | `--size 2560x1440 --kind screen-1440` |
| | encode CPU ms | 27.71 (26.77-30.94) | 24.06 | |
| | decode `h` p50 / p95 ms | 2.65 / 5.35 | | |
| | keyframe `h` kB · worst second `h` kB | 698, 513 · 1 543 | | |
| Screen 1440p, video window | encode wall p50 / p95 ms | 10.80 / 12.54 | 6.46 / 8.51 | |
| | encode CPU ms | 28.75 (23.85-31.56) | 21.25 | |
| | keyframe `h` kB · worst second `h` kB | 551, 419 · 1 812 | | |

Conversions (engine code, one thread, p50): BGRA to I420 (`yuv`, "Balanced") 0.80 ms at 1080p,
1.48 ms at 1440p; NV12 to I420 (Windows' GPU video processor output, de-interleaved on the CPU)
0.55 ms and 0.94 ms; I420 to BGRA for display 0.30 ms at 720p, 1.0 ms at 1080p, 2.1 ms at 1440p.
No picture was dropped by rate control in any run. The worst seconds stay within the server's
`h` budget (a 1.25 MB bucket refilled at 1.25 MB/s, `domain/video_rules.rs:710`), but **not
within the per-sender cap at 1440p**: the three layers' worst second (payload only, sliding) is
1.80 MB for the text scroll and 2.09 MB for the video window, against 1.5 MB per fixed one-second
window for everything a sender sends (`voice/media.rs:49`, `counts_within` at `:507`); packets
over it are dropped. 1080p stays under it (1.29 MB). Not checked in a live call.

**Under load** (the first hour, processor at 100 %), the same 1080p screen took 100 ms of wall
time and 119 ms of CPU per picture (p50) instead of 7 and 15: libvpx's VP8 row threads wait for
each other, so a descheduled thread stalls the others and the waiting burns CPU. A share on a
busy machine (a game) is exactly this case. Not yet profiled; see the gains.

### Video, what each desktop decodes and encodes today (read in the code)

| | Windows | macOS | Linux |
|---|---|---|---|
| Camera encode | VP8, libvpx, CPU (`simulcast.rs`) | VP8, CPU | VP8, CPU |
| Screen encode | VP8, CPU, after GPU shrink and NV12 (`windows_video_processor.rs`) | VP8, CPU | H.264 on the GPU through VA-API, zero copy, 30 or 60 fps (ADR-0054, ADR-0058); VP8 on X11 or without VA-API |
| VP8 decode | libvpx, CPU, 2 threads (`video_receiver.rs:29`) | same | same |
| H.264 decode | Media Foundation's `CMSH264DecoderMFT`, no D3D manager, so software (`h264_media_foundation.rs`) | VideoToolbox, hardware | FFmpeg, software (`h264_ffmpeg.rs`) |
| Display | I420 to BGRA on the CPU (`video_receiver.rs:129`) | I420 to NV12 on the CPU | I420 to BGRA on the CPU |

### Voice, desktop engine

Opus as `codec.rs` sets it (VoIP, in-band FEC planned for 10 % loss, no DTX, 64 kbit/s), a seeded
speech-like signal of 60 s, five runs (`opus_cost_bench`, plain build):

| Setting | Packets | Opus mode | Payload kbit/s | Encode µs per 10 ms | Encode p99 µs per packet | Decode µs per 10 ms | Concealment µs | FEC recovery µs |
|---|---|---|---|---|---|---|---|---|
| **Desktop today** (complexity 9 by default, 20 ms, FEC on) | 50/s | hybrid 100 % | 48.1 | 260.5 (259.7-263.2) | 757 | 25.8 | 49.8 | 45.5 |
| 20 ms, FEC off | 50/s | CELT 60 %, hybrid 40 % | 50.5 | 134.5 | 536 | 20.7 | 61.1 | 41.2 |
| 10 ms, FEC on | 100/s | hybrid 100 % | 54.8 | 265.6 | 413 | 27.8 | 27.8 | 24.5 |
| 10 ms, FEC off | 100/s | hybrid 94 % | 59.3 | 214.2 | 339 | 27.3 | 29.3 | 26.4 |
| complexity 10 (any row) | | same modes | same | within 2 % of complexity 9 | | | | |

- libopus 1.6.1's default complexity is **9** (read back with `OPUS_GET_COMPLEXITY`), which is
  what ADR-0066 says; 10 changes nothing measurable here.
- The look-ahead is 6.5 ms whatever the setting.
- **FEC decides the mode.** With FEC on and 10 % expected loss, libopus switches to SILK (hybrid)
  "even at high rates to enable use of that FEC" (`OPUS_SET_INBAND_FEC` = 1, libopus 1.6
  documentation): every packet is hybrid at 64 kbit/s, and the encoder costs twice as much
  (260 against 134 µs per 10 ms). Hybrid codes the band under 8 kHz with SILK and only the top
  with CELT, and part of each packet is the previous one's redundancy (48.1 kbit/s of payload for
  64 asked). Whether that costs fidelity on real voices at 64 kbit/s is not measured here (the
  signal is synthetic); `docs/voice-quality-bench.md` has the tools.

Processing chain per 10 ms frame, three runs, the engine's own `VoiceProcessor` with a far end
playing (`opus_cost_bench --features voice-lab`): **product (echo canceller, RNNoise limited to
10 dB, AGC2 after) 99.5 µs mean (94-113), p99 140 µs**; without RNNoise 77 µs, without echo
canceller 67 µs, without automatic gain 89 µs. So RNNoise costs about 23 µs, the echo canceller
about 33 µs, AGC2 about 10 µs: 1 % of one core in all.

Receive side (jitter buffer, decoder, drift steering) per 10 ms played: 61 to 68 µs mean, p99
150 to 177 µs, whatever the loss. Packets lost: 148, 316, 638 of 3 000 at 5, 10, 20 %. Latency
from the encoder's input to the played sound (one-way network of 20 ms included, chain
excluded), by envelope correlation after 20 s: **59 ms without jitter** (so 39 ms of codec and
buffer), 109 to 112 ms with 20 ms of jitter, 190 to 212 ms with 60 ms. Speech quality under loss
(PESQ-WB, holes) was measured on real voices in `docs/voice-quality-bench.md` ("Packet loss and
jitter") and is not repeated.

Mouth-to-ear budget of the desktop, read in the code (one-way network excluded):

| Stage | Delay | Where |
|---|---|---|
| Capture device period + engine poll | about 10 + up to 5 ms | `devices.rs`, `audio_engine.rs:38` (`WORK_PERIOD` 5 ms) |
| RNNoise | 10 ms (one frame) | ADR-0066 |
| Opus packet + look-ahead | 20 + 6.5 ms | `audio_format.rs` (`SAMPLES_PER_PACKET`), measured |
| Jitter buffer | 40 ms minimum target, up to 200 ms | `jitter_buffer.rs:18` (2 packets) |
| Output queue + device period | 30 + about 10 ms | `playback.rs:13` |
| **Total** | **about 130 ms** before the network | |

### Real calls, web client (headless Chromium, VP8, Opus)

| Measure | 2 people | 4 people | Command |
|---|---|---|---|
| Click on the channel to ICE connected (joiners after the first) | 234 to 311 ms | 230 to 328 ms | `web_call.mjs --participants N` |
| Click to DTLS connected | 304 to 374 ms | 299 to 385 ms | |
| Click to first audio packet received | 360 to 401 ms | 363 to 441 ms | |
| Microphone granted (fake device) | 12 to 22 ms | 13 to 31 ms | |
| Screen share: click to sharer's first encoded picture | 85 to 155 ms | 155 ms | |
| Screen share: click to watcher's first picture | **2 301 to 3 867 ms**, always the 480 x 270 `q` layer | 2 450 to 2 638 ms | |
| Screen share: click to the full 1920 x 1080 layer | **4 432 to 8 473 ms** | 8 859 to 8 888 ms | |
| Audio jitter buffer delay / target (Chromium) | 30 to 35 / 20 ms | 37 to 67 / 40 to 60 ms | |
| Audio concealed, packets lost | 0 %, 0 | 0 to 0.1 %, 0 | |
| Outbound Opus | 48 to 64 kbit/s (VBR around the channel's 64) | same | |
| Screen `h` encode / decode (fake 20 fps screen) | 2.8 ms / 0.7 to 2.3 ms per picture, libvpx both ways, `qualityLimitationReason` none | 3.1 to 4.2 / 2.1 to 2.6 ms | |
| Browser CPU, voice only (all contexts) | renderer 27 %, GPU 6 %, audio 3 % of a core | renderer 89 %, GPU 17 %, audio 8 % | |
| Browser CPU, screen watched + one camera | renderer 62 %, GPU 19 % | renderer 134 %, GPU 48 % | |

All on one machine over loopback (round trip 0 ms, no loss): these are the floor of what a real
network gives.

## Codecs compared on the same pictures

Same y4m input, one layer, real-time constant-rate modes at the engine's top-layer rate and at
75 % and 50 % of it. FFmpeg settings: `tools/perf/media/codec_compare.py`. "Rate for VP8's
quality" interpolates each codec's rate-quality points at the SSIMULACRA2 the engine's VP8 top
layer reaches; "better even at its lowest rate" means the codec at half VP8's rate still looks
better. Encode CPU of hardware encoders is CPU only (the GPU's time is not counted).

### Steady state (10 s, the first 3 s not scored)

`codec_compare.py --frames 300 --warmup 90 --rates 1,0.75,0.5`

| Sequence (VP8 engine: kbit/s, SSIMULACRA2) | VP8, FFmpeg's libvpx | VP9 (libvpx speed 8) | AV1 libaom rt speed 8 | AV1 AMF (GPU) | H.264 AMF (GPU) |
|---|---|---|---|---|---|
| Camera FourPeople 720p (1 483, 62.7) | -8 % | -12 % | -32 % | **-36 %** | -19 % |
| Screen 1080p still code + pointer (4 943, 75.3) | -42 % | -15 % | better at half rate (96) | better at half rate (94, at 0.6 Mbit/s) | better at half rate (84 at 2.3 Mbit/s) |
| Screen 1080p video window (4 893, 73.9) | -32 % | +1 % (overshoots its rate) | better at half rate | better at half rate (82) | better at half rate (78) |

Encode CPU per picture (steady state, partly loaded): VP8 engine top 4.5 ms (camera) to 13.8 ms
(1080p screen), all layers 7.1 to 14.8; VP9 3.2 to 8.9; libaom AV1 14 to 25; AMF AV1 and H.264
1.4 to 2.8 ms of CPU. Decode CPU, software (2 threads) and D3D11VA: VP8 0.9 to 2.2 ms (no hardware
VP8 decoder on this GPU through D3D11VA); VP9 1.1 to 3.4 / 0.1 to 0.8; AV1 0.9 to 3.7 / 0 to 0.4;
H.264 0.6 to 1.2 / 0.1 to 0.5.

### First seconds included (5 s, every picture scored)

`codec_compare.py --rates 1,0.75,0.5` (loaded): the start weighs heavily, and the engine's VP8
looks worse than FFmpeg's libvpx (camera 52.6 against 63.2 at the same rate). The cause is the
**rate buffer**: the engine (as Chrome) uses 0.5 s initial, 0.6 s optimal and 1 s total, against
libvpx's default 4 / 5 / 6 s, so its first keyframe gets 383 kB instead of 833 kB at 1080p and the
pictures after it stay soft for a second or two. Same encoder, FFmpeg, on the 1080p pointer scene:

| rate buffer | first keyframe | worst second | SSIMULACRA2 (5 s) |
|---|---|---|---|
| 1 s (engine) | 383 kB | 1 488 kB | 73.2 |
| 2 s | 531 kB | 1 349 kB | 82.8 |
| 3 s | 654 kB | 1 374 kB | 86.5 |
| libvpx default (6 s) | 833 kB | 1 364 kB | 88.9 |

(camera: 55.1, 59.2, 60.4, 63.0). The worst second does not grow, because the keyframe borrows
from the following pictures. `cpu-used` (-6 fixed against 6 adaptive, or -4), the quantizer range
(2 to 52 or 56) and the intra cap change nothing measurable.

Per sequence at the engine's rate (SSIMULACRA2, 5 s; VP8 engine first):

| Sequence | VP8 engine | VP8 FFmpeg | VP9 | AV1 libaom | AV1 AMF | H.264 AMF | H.264 MF | H.264 x264 |
|---|---|---|---|---|---|---|---|---|
| Camera FourPeople 720p | 52.6 | 63.2 | 68.3 | 66.9 | 68.5 | 65.7 | 59.1 | 57.1 |
| Camera synthetic 720p | 50.9 | 57.4 | 66.7 | 61.3 | 67.8 | 65.2 | 66.0 | 59.1 |
| Screen 1080p text scroll | 63.3 | 72.3 | 87.2 | 89.3 | 89.7 | 73.2 | 64.8 | 58.3 |
| Screen 1080p pointer | 65.2 | 85.4 | 91.1 | 90.6 | 88.9 | 76.3 | 61.5 | 60.7 |
| Screen 1080p video window | 63.7 | 78.1 | 80.0 | 78.9 | 79.3 | 72.6 | 59.4 | 52.7 |
| Screen 1440p text scroll | 61.9 | 79.2 | 86.4 | 88.8 | 89.4 | 73.0 | 63.2 | 53.4 |
| Screen 1440p video window | 61.2 | 77.8 | 77.8 | 79.0 | 80.6 | 73.9 | 57.0 | 47.7 |

Full tables (every rate, PSNR, CPU, decode): run `codec_report.py` on the JSON lines. SVT-AV1 in
its RTC mode gave broken screens (SSIMULACRA2 below 0) through this FFmpeg build: left out, not
concluded. Media Foundation's H.264 (`h264_mf`, AMD's encoder behind Media Foundation) is clearly
worse than the same GPU through AMF. VP9 and AMF's AV1 do not hold a constant rate on still
screens (VP9 sent 6.9 Mbit/s for 5 asked; AV1 AMF 0.6 for 5, because it needed no more).

## Causes found

1. **A watched screen starts blurred for 4 to 9 seconds** (web sender, every watcher). The server
   asks the sharer for `q` and `h` 63 ms after the click (`VOICE_VIDEO_LAYERS [q,h]`), but
   Chromium only encodes `h` once its send-side bandwidth estimate has climbed: it started at
   213 kbit/s and reached 643 kbit/s at 4.6 s and 1 373 kbit/s at 9.6 s on a loopback link without
   loss. Meanwhile the server counts `h`, then `l`, as lost layers after a second of silence
   (`SILENCE_OF_A_LOST_LAYER`, `domain/video_rules.rs:35`), so watchers get `q` (480 x 270) first,
   at 2.3 to 3.9 s, and the layer list flaps between `[q,h]` and `[q,l,h]` every second
   (`setParameters` each time, `voice-session.svelte.ts:1165`). The same holds for cameras.
   Likely causes, to confirm: the SFU's answer gives Chromium no start bit rate
   (`x-google-start-bitrate`, a libwebrtc extension) and nothing to probe with; whether `str0m`'s
   transport-wide feedback reaches the sender as Chromium expects is not checked
   (`str0m` enables it when the offer has `transport-cc`, `vendor/str0m/src/change/sdp.rs:1255`).
2. **VP8's 1 s rate buffer** (`vp8_shim.c`: `rc_buf_initial_sz` 500, `optimal` 600, `sz` 1000)
   makes the first keyframe small and the first seconds soft: 10 to 20 SSIMULACRA2 points over
   the first 5 s of a screen, 10 on a camera, for the same worst second.
3. **VP8 is the costliest choice for screens.** At equal quality on still and mixed screens,
   H.264 on the GPU (AMF) needs half the rate or less and 2 to 3 ms of CPU instead of 11 to 15;
   AV1 on the GPU even less. On cameras the spread is smaller (VP9 -12 %, H.264 AMF -19 %,
   AV1 -32 to -36 %).
4. **libvpx's threads under load**: 7 to 15 times the wall and CPU time per picture while the
   machine was saturated (above).
5. **CPU copies on the desktop's video path** (Windows): the GPU shrinks and converts the screen
   to NV12, then the CPU reads it back, de-interleaves it to I420 (0.55 ms at 1080p), libvpx
   encodes it, and on the receiving side libvpx decodes on the CPU and the result is converted to
   BGRA on the CPU (1.0 ms at 1080p, 2.1 ms at 1440p) before GPUI uploads it again. H.264 is
   received through a software decoder on Windows and Linux.
6. **FEC forces hybrid Opus** at 64 kbit/s on the desktop (above), doubling the encoder's cost and
   leaving CELT's full-band coding to the top band only; a fixed 10 % loss is planned for even on
   a clean link (`codec.rs:10`), where Chromium adapts it to the measured loss.
7. **A 1440p VP8 share from the desktop can pass the server's 1.5 MB per-sender second** at its
   start and at each keyframe asked (above): the server then drops packets, watchers lose
   pictures and ask for keyframes, which are the largest frames. ADR-0058 checked this budget for
   the GPU's H.264 path, not for VP8.
8. **The desktop's audio path is about 130 ms before the network**, of which the 40 ms minimum
   jitter target and the 30 ms output queue are the largest knobs; Chromium ran its jitter buffer
   at a 20 ms target on the same link.

## Gains, ranked

Gain, cost, risk; **owner** marks a decision for the owner (codec, published clients' behaviour,
`/api/v1`, gateway `v=1`, ADRs).

| # | Change | Gain (measured or estimated) | Cost | Risk | Decision |
|---|---|---|---|---|---|
| 1 | Give senders a start rate and stop the lost-layer flapping at the start of a video: `x-google-start-bitrate` (and possibly `min`) on video in the SFU's answer, or not counting a layer as lost before the sender's estimate could carry it (e.g. the first 5 s), then measure with `web_call.mjs` | Full-resolution screen at under 1 s instead of 4.4 to 8.9 s; first picture at under 0.5 s instead of 2.3 to 3.9 s (estimate) | Small: SDP text in `voice/media.rs:113` or a rule in `video_rules.rs` | Low; an SDP extension unknown to Firefox and Safari is ignored; must not raise the rate on slow links | Lead (server and web; answer stays v1) |
| 2 | VP8 rate buffer of 2 to 3 s for screens (`vp8_shim.c`), keeping the worst second under the server's budget | +10 to 13 SSIMULACRA2 over the first 5 s of a screen at the same worst second (measured with FFmpeg's libvpx); desktop sender only, browsers keep theirs | Tiny | Low: a larger keyframe takes longer to arrive (654 against 383 kB at 1080p, about 0.5 s at 10 Mbit/s); check the per-sender budget | Lead |
| 3 | H.264 on the GPU for the desktop's screens and cameras on Windows (AMF or Media Foundation with the right settings) and macOS (VideoToolbox), as Linux does through VA-API (ADR-0054) | At equal quality half the rate or less on screens, -19 % on cameras; encode CPU 2 to 3 ms instead of 11 to 15 ms at 1080p | Large: an encoder per OS (Media Foundation's or AMF's); `h264_mf` with defaults was poor, AMF good | Medium: drivers vary; web watchers must decode H.264 (ADR-0052 already allows it) | **Owner** (ADR-0052 extends; desktop only) |
| 4 | Hardware decoding on the desktop: D3D11 (DXVA) for H.264 on Windows, VA-API on Linux, and a GPU colour conversion instead of I420 to BGRA on the CPU | 1 to 2 ms CPU per 1080p picture decoded, more at 1440p; matters with 9 tiles | Medium | Medium (drivers, fallbacks) | Lead |
| 5 | AV1 (or VP9) for screens later: AV1 on recent GPUs (RX 9000, RTX 40, Arc, Apple M3) gives the best quality per bit measured; VP9 in software is only 12 to 15 % better than VP8 at a similar CPU | -30 % or better at equal quality | Very large: SFU path for AV1 (dependency descriptor, SVC or simulcast), browser support, fallbacks | High | **Owner** (new ADR superseding ADR-0035/0052 on codecs) |
| 6 | Opus: plan FEC for the loss the receivers report (RTCP), as browsers do, instead of a fixed 10 %; or FEC mode 2; and measure CELT-only against hybrid at 64 kbit/s on real voices with `tools/voice-bench` | Encoder CPU halved on clean links (260 to 135 µs per 10 ms); possibly a more faithful top band | Small | Medium: loss protection must stay where loss exists | **Owner** (ADR-0066's fidelity choices) |
| 7 | Desktop audio latency: jitter target minimum 20 ms instead of 40 where the measured jitter allows (as Chromium), output queue 30 to 20 ms where the device's period allows | About -20 to -30 ms mouth to ear | Small | Medium: underruns on loaded machines; measure with the voice bench's jitter suites | Lead |
| 8 | Check a 1440p VP8 share from the desktop against the per-sender cap in a live call (server log of dropped packets, watchers' keyframe requests); if it passes, a cap measured over a sliding second, or a slightly smaller `h` keyframe cap for 1440p | No lost pictures at the start of 1440p shares (estimate) | Small | Low | Lead |
| 9 | Fewer libvpx threads, or a lower priority for the encoding thread, when the machine is busy; profile the stall first | Avoids the 7 to 15 times slowdown measured under saturation | Small to measure | Low | Lead |

Not ranked, worth knowing: the web client stays at VP8 30 fps everywhere; DTX stays off
(ADR-0066); 10 ms Opus packets would save 10 ms of latency for twice the packets (the server's
per-participant packet budget assumes 50 a second) and more overhead. Screen sound and music
quality for shares were not measured here.

Found on the way: `mellow_media::lab::OpusVariant::product()` (`lab.rs:871`) still describes
32 kbit/s with DTX, not ADR-0066's encoder; `opus_cost_bench` builds the right one itself.

## Not measured, and why

- **The desktop client in a live call** (join time, CPU with camera and screen): it can only be
  driven through its window (`dev/run.ps1` and `dev/ui.ps1`, machine-local), another agent was
  using the desktop and the instance at the time, and its media integration tests
  (`crates/mellow-media/tests/*_through_a_real_server.rs`) need a server, which does not run on
  Windows. The engine's encode and decode costs above are what a call would run; its join time is
  not known.
- **Screen quality in real calls**: headless Chromium's fake screen is a simple 20 fps animation,
  so the call measures timing, not quality.
- **GPU time** of hardware encoders and decoders (only their CPU time is counted).
- **Speech quality** of the settings above on real voices (the bench's signal is synthetic).
- **Bad networks for video** (loss, jitter, a slow uplink) and more than 4 participants.
- **macOS and Linux**: every figure comes from this Windows machine.

## References

- libopus 1.6 encoder controls, `OPUS_SET_INBAND_FEC` and `OPUS_SET_COMPLEXITY`:
  <https://opus-codec.org/docs/opus_api-1.6/group__opus__encoderctls.html>
- `x-google-start-bitrate` and simulcast start rates (libwebrtc extensions, reported effects vary;
  measure before relying on them): discuss-webrtc,
  <https://groups.google.com/g/discuss-webrtc/c/udyHHPnrQMo>, and LiveKit's Android SDK,
  <https://github.com/livekit/client-sdk-android/pull/973>
- Xiph test media (FourPeople): <https://media.xiph.org/video/derf/>
