# Voice quality bench

An offline bench that plays real recordings through the desktop's own voice chain and through
variants of it, scores every output, and builds a listening page. It measures; it changes no
default. The owner listens and decides before any default moves.

Measured on 2026-12-08, AMD Ryzen 7 9800X3D, Windows 11, release build, libopus 1.6.1.

**Two iterations.** The first ranked chains mostly by DNSMOS and noise removed. After listening,
the owner asked for the opposite priority: stay as close as possible to the clean voice (no cuts,
no added bass or treble, no hiss, no pops), and only then remove noise. That second pass,
[Iteration 2: fidelity first](#iteration-2-fidelity-first), replaces the first pass's
recommendation; the first pass's measurements below still hold.

## Summary (iteration 1)

| Question | Answer, with the number that settles it |
|---|---|
| Is the current noise suppression good? | RNNoise (desktop "Advanced", web default) is the best of what ships: DNSMOS OVRL 2.16 → 2.76 over 112 noisy conditions, residual noise 23 dB under the voice. WebRTC's suppressor ("Standard") reaches only 2.47, even at its strongest level (2.50). |
| Is there a better suppressor? | DeepFilterNet 3: OVRL 3.03, PESQ-WB 1.73 (RNNoise 1.57), residual 48 dB under the voice, 1.6 clicks/min left from keyboards and mice (RNNoise 19). It wins from 10 dB SNR down (0 dB: 2.89 against 2.32) but loses on easy and clean input (20 dB: 3.01 against 3.18; clean voice: PESQ 3.07 against 3.83, SIG 3.49 against 3.70), costs 0.4 ms per 10 ms natively (15 times RNNoise), 1.2 ms in WebAssembly, adds 30 ms of latency, and cannot pass `cargo deny` today. A candidate for an opt-in "maximum" mode after listening, not a default yet. |
| Does the chain cut syllables? | Yes. RNNoise loses the start of words over low noise: over a -65 dBFS fan, 55 % of word onsets lose more than 6 dB (median 10.9 dB) against the middle of the same word. Running the automatic gain *before* RNNoise (current order) makes it worse; moving it after RNNoise brings a quiet voice's onset loss from 13.0 to 9.4 dB and a loud one's from 10.2 to 1.8 dB. Opus DTX adds about 3 dB more. The manual sensitivity gate cuts word ends: 25 to 33 % of offsets lose more than 6 dB (automatic: 0 to 8 %). |
| Is the automatic gain pumping? | No measurable pumping from AGC2 itself (switching it off leaves the gain wobble unchanged); the wobble comes from the suppressor. AGC2 brings a -42 dBFS voice to -26.6 and leaves a -16 dBFS one at -16.2 (10 dB output spread for 26 dB of input). |
| Is 32 kbit/s Opus enough? | It is full band already (forcing full band changes nothing) and spends only 21 kbit/s on average thanks to VBR and DTX. 48 kbit/s adds 0.12 PESQ-WB on clean voice (4.07 → 4.19) for 31 kbit/s actually sent; 64 kbit/s adds 0.15; beyond that nothing measurable. DTX costs 0.19 PESQ-WB and 0.03 STOI on clean voice (it clips onsets) for 10 % of the bitrate. |
| Lost packets? | The decoder's deep PLC (libopus complexity 5, already compiled into libopus 1.5+, desktop only) halves the audible holes in burst losses (10 % bursts: 14.6 → 6.2 holes/min) and adds up to 0.27 PESQ-WB under loss (between -0.03 and +0.27 by condition), at no cost while nothing is lost. DRED at 64 kbit/s is the strongest under heavy loss (20 % random: PESQ-WB 2.69 → 3.15) but needs libopus with DRED on both ends (desktop only). |
| Clicks, robot, holes from the network path? | No clicks from the jitter buffer, drift steering or concealment in any condition (0 to 2.7 extra clicks/min, at the detector's noise floor). The drift-steering resampler (cubic) distorts high frequencies while it steers: THD+N -27 dB at 12 kHz, -12 dB at 18 kHz; a sinc resampler is clean (-136 dB) for 13 times the CPU (26 µs per voice per 10 ms). |
| Echo? | The echo canceller removes 69 to 73 dB of echo with the engine's delay hint; a wrong hint (0 or 150 ms) drops it to 24 dB in one of two scenes. |
| Mixing several loud voices? | The output limiter does its job: distortion -23 dB against -16 dB for plain clipping with three voices at 200 %. A look-ahead limiter gains 1.5 dB more; low priority. |

The recommended defaults, with what each one buys and costs, are at the end
([Recommendation](#recommendation)). The listening page is built locally (see
[Listening page](#listening-page)); nothing here replaces listening to it.

## What the bench runs

**The same code as the desktop.** The `voice-lab` Cargo feature of `mellow-media` (off in every
normal build, never enabled by the desktop) adds `mellow_media::lab` (`crates/mellow-media/src/lab.rs`)
and the runner `crates/mellow-media/examples/voice_bench.rs`. Wherever a variant equals what the
desktop does, the desktop's own types run: `VoiceProcessor`, `InputGate`, `VoiceEncoder`,
`ReceiveSlot` (jitter buffer, `VoiceDecoder`, drift steering), `PeakLimiter`, `StreamResampler`.
Variants re-assemble the same building blocks (sonora, nnnoiseless, libopus) with other settings;
tests in `lab.rs` check that each re-assembly, set like the desktop, gives the desktop's
bit-exact output (processing chain with and without echo, Opus packets, the receive side under
burst loss, jitter and clock drift). The only product-code changes are visibility: `ReceiveSlot`
and its `new` and `render` became `pub(crate)`, and a `#[cfg(feature = "voice-lab")]` method
pushes a packet into a slot.

The feature also builds libopus with its neural features (`opusic-sys` features `dred` and
`osce`, the same bundled libopus 1.6.1 sources) so the decoder's complexity (deep PLC, LACE,
NoLACE) and DRED can be measured through raw calls the `opus` crate does not expose. No crate
is added to `Cargo.lock` (`opusic-sys` was already there, through `opus`).

**Frame by frame, as the audio engine runs.** Each 10 ms frame: the far end's frame to
`analyze_playback`, the microphone frame through `process_capture` with the engine's delay hint
(40 ms unless stated), the gate (closed frames zeroed, as `process_microphone_frame` does), then
20 ms packets to the encoder. Packets cross a simulated network: random or Gilbert-Elliott burst
loss (mean burst 3 packets), per-packet delay `base (20 ms) + jitter x |N(0,1)|` (so they can
arrive out of order), and optionally a sender clock off by some ppm. The receiver's clock plays
a frame every 10 ms, pushing first the packets that arrived meanwhile, exactly as
`receive_packets` then `mix_one_frame` do. Everything is seeded and deterministic.

**DeepFilterNet 3** is not in the product: it runs before the chain (whose own suppressor is
then off) through `tools/voice-bench/dfn`, a separate Cargo project on libDF (MIT or Apache-2.0)
with tract, one 10 ms hop at a time, its 30 ms algorithmic delay removed offline. The same tool
builds for `wasm32-wasip1` with SIMD to measure its WebAssembly cost.

## Corpus

Downloaded by `tools/voice-bench/corpus.py` from pinned URLs (or a pinned byte range of a file,
or one member of a remote zip read through HTTP ranges), each checked against a pinned SHA-256.
Nothing is committed; the data directory lives outside the repository. Files are only read as
audio (ffmpeg, soundfile), with Python in isolated mode.

| Name | Source | Licence |
|---|---|---|
| en_male, en_female (and their "anger" takes for loud voices) | EARS dataset (Richter et al., 2024), speakers p007 and p002, 48 kHz anechoic | CC BY-NC 4.0 (local measurement only, never redistributed) |
| fr_female | SIWIS French Speech Synthesis Database, part 4, 44.1 kHz studio | CC BY 4.0 |
| fr_male | LibriVox, *Arsène Lupin contre Herlock Sholmès*, chapter 1 (128 kbit/s MP3, 44.1 kHz; band-limited near 16 kHz) | Public domain |
| fan | Gravity Sound, *Fan* (Wikimedia Commons) | CC BY 4.0 |
| keyboard | *Typing on Keychron V1 Ultra (Red Linear Switch)* (Wikimedia Commons) | CC BY 4.0 |
| mouse_click | *Computer Mouse Click* (Wikimedia Commons), repeated at random 0.15 to 1.2 s intervals | CC0 |
| street | Extemporalist, *Urban Street on a Rainy Afternoon* (Wikimedia Commons) | CC0 |
| children | foongaz, *city playground Boxhagener Platz Berlin* (Wikimedia Commons) | CC0 |
| dog | Luis Alvaz, *Seis perros ladrando* (Wikimedia Commons) | CC BY-SA 4.0 |
| babble | unfa, *another crowd* (Wikimedia Commons) | CC0 |
| DNSMOS P.835 and P.808 models | microsoft/DNS-Challenge at commit `6412bc58` | CC BY 4.0 |

Each clip is 3 s of noise alone, 24 s of speech, 1 s of tail (28 s), speech at -26 dBFS active
level (a simple ITU-T P.56), noise scaled to 20, 10, 5 or 0 dB SNR, the sum clipped at full scale
as a converter would. Rooms are synthetic (direct path, sparse early reflections, exponential
tail, RT60 0.6 s for reverberation and 0.3 s for the speaker-to-microphone echo path, 30 ms
device delay and a little speaker distortion).

## Measures

`tools/voice-bench/metrics.py`. Outputs are aligned on the reference by each chain's fixed
latency (measured once on clean speech), or by cross-correlation for the codec and network path.

- **PESQ-WB** (ITU-T P.862.2, 16 kHz, `pesq` package), **STOI**, **SI-SDR** against the clean
  reference. SI-SDR punishes any time-varying gain (automatic gain), so it is reported but not
  used to rank.
- **DNSMOS P.835** (SIG voice, BAK background, OVRL overall) and **P.808**, non-intrusive, from
  Microsoft's ONNX models run locally (`onnxruntime`), as `dnsmos_local.py` computes them.
- **Residual noise**: output level in frames at least 150 ms from any speech (after the first
  second), absolute (dBFS) and against the output's speech level.
- **Syllables cut**: for every word (a run of active reference frames after 100 ms of silence),
  the gain applied to its first (or last) 50 ms against the gain applied to its middle
  (150 to 300 ms in), both above 150 Hz. Median over words, and the share of words losing more
  than 6 dB. In noisy conditions the reference is clean, so removing the noise that sat on a
  quiet onset also counts; compare variants with each other there, and read absolute values
  on clean or low-noise conditions.
- **Gain wobble**: standard deviation of the gain applied to the voice in 50 ms steps around its
  1 s trend (above 150 Hz). Pumping raises it; so does a suppressor's spectral gain.
- **Clicks**: 1 ms bursts above 3 kHz at least 20 dB over the surrounding 30 ms and above
  -55 dBFS, minus those of the reference, per minute.
- **Holes**: runs of 20 ms or more inside speech where the output is 20 dB under what was sent,
  each second realigned within 80 ms (a jitter buffer changes its delay after pauses).
- **High-frequency balance**: 8 to 20 kHz against 0.3 to 4 kHz, output minus reference (bandwidth
  lost by the codec).
- **CPU**: wall time per 10 ms frame on one thread, release build, the rest of the machine idle.

ViSQOL (a full-band codec measure) was not available offline; PESQ-WB stops at 8 kHz, so
bandwidth is checked with the high-frequency balance.

## Running it again

From a clean checkout, on Windows (put the build tools of `dev/winenv.sh` on `PATH`), Linux or
macOS:

```bash
cargo build -p mellow-media --release --features voice-lab --example voice_bench
CARGO_TARGET_DIR=target/dfn cargo build --release --manifest-path tools/voice-bench/dfn/Cargo.toml
cd tools/voice-bench
uv sync
DATA=/somewhere/outside/the/repository/voice-bench/data
uv run python -I corpus.py --data "$DATA"
uv run python -I bench.py --data "$DATA" --bench ../../target/release/examples/voice_bench \
    --dfn ../../target/dfn/release/voice-bench-dfn
uv run python -I report.py --data "$DATA"            # writes $DATA/report.md, every table below
uv run python -I listen.py --data "$DATA" --out "$DATA/../listen" --recommended rnnoise_agc_after
cargo test -p mellow-media --features voice-lab --lib lab   # the equivalence tests
```

(add `.exe` to the binaries on Windows). `bench.py --suites denoise,gate` runs a subset;
results are cached per job, so a rerun only computes what is missing. The whole run takes about
40 minutes on 12 threads, most of it scoring. DeepFilterNet as WebAssembly:

```bash
RUSTFLAGS="-C target-feature=+simd128" CARGO_TARGET_DIR=target/dfn \
  cargo build --release --target wasm32-wasip1 --manifest-path tools/voice-bench/dfn/Cargo.toml
node tools/voice-bench/dfn/run-wasi.mjs target/dfn/wasm32-wasip1/release/voice-bench-dfn.wasm <dir> 100 in.f32 out.f32
```

## Results

Variant names: `product` is the desktop's default chain (high-pass, echo canceller, RNNoise,
AGC2 adaptive before RNNoise, automatic sensitivity, Opus 32 kbit/s with FEC for 10 % and DTX,
decoder complexity 0). `no_ns`: the same without suppressor. `webrtc_*`: WebRTC's suppressor at
a level ("moderate" is the desktop's "Standard"). `rnnoise_agc_after`: the automatic gain moved
after RNNoise. `dfn3`: DeepFilterNet 3 with no attenuation limit; `dfn3_att30`: limited to 30 dB.

### Noise suppression

All noisy conditions: 7 noises x 4 SNRs x 4 voices (112 each).

| variant | PESQ-WB | STOI | SIG | BAK | OVRL | P.808 | residual re voice dB | onset loss dB | onsets cut % | gain wobble dB | clicks/min | chain latency ms |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| input | 1.37 | 0.78 | 2.88 | 2.29 | 2.16 | 2.93 | -9.7 | -6.28 | 1.9 | 5.01 | 49.1 | 0 |
| product | 1.57 | 0.79 | 3.27 | 3.47 | 2.76 | 3.18 | -23.3 | 7.21 | 43.2 | 5.40 | 19.2 | 19.7 |
| no_ns | 1.52 | 0.78 | 3.03 | 2.34 | 2.23 | 2.92 | -5.9 | -6.32 | 1.0 | 4.96 | 45.1 | 9.8 |
| webrtc_moderate | 1.53 | 0.77 | 3.23 | 2.72 | 2.47 | 3.17 | -9.6 | -2.99 | 4.7 | 4.79 | 30.8 | 15.7 |
| webrtc_high | 1.50 | 0.76 | 3.24 | 2.82 | 2.50 | 3.21 | -11.0 | -1.74 | 12.9 | 5.02 | 26.6 | 15.7 |
| webrtc_veryhigh | 1.46 | 0.75 | 3.21 | 2.88 | 2.50 | 3.22 | -11.9 | -0.92 | 20.0 | 5.24 | 24.5 | 15.7 |
| rnnoise_agc_after | 1.59 | 0.78 | 3.26 | 3.43 | 2.74 | 3.18 | -19.7 | 5.43 | 39.8 | 5.43 | 18.2 | 19.7 |
| dfn3 | 1.73 | 0.80 | 3.34 | 3.92 | 3.03 | 3.58 | -47.9 | 7.83 | 41.3 | 8.46 | 1.6 | 9.8 + 30 |
| dfn3_att30 | 1.80 | 0.80 | 3.41 | 3.60 | 2.93 | 3.50 | -27.4 | 3.39 | 33.1 | 4.36 | 21.6 | 9.8 + 30 |

Clean voice (nothing to remove: what each chain costs a voice):

| variant | PESQ-WB | STOI | SIG | OVRL | onset loss dB | onsets cut % |
|---|---|---|---|---|---|---|
| product | 3.83 | 0.97 | 3.70 | 3.45 | -0.87 | 10.0 |
| no_ns | 4.01 | 0.99 | 3.70 | 3.45 | -1.08 | 0 |
| webrtc_moderate | 3.74 | 0.98 | 3.67 | 3.45 | -1.94 | 0 |
| webrtc_veryhigh | 3.19 | 0.97 | 3.65 | 3.43 | -2.45 | 2.5 |
| rnnoise_agc_after | 3.91 | 0.98 | 3.70 | 3.44 | -0.62 | 7.5 |
| dfn3 | 3.07 | 0.93 | 3.49 | 3.14 | 1.95 | 27.5 |
| dfn3_att30 | 3.17 | 0.93 | 3.50 | 3.15 | 1.72 | 27.5 |

DNSMOS OVRL by SNR (7 noises, 4 voices):

| variant | 20 dB | 10 dB | 5 dB | 0 dB |
|---|---|---|---|---|
| input | 2.88 | 2.23 | 1.88 | 1.65 |
| product | 3.18 | 2.89 | 2.65 | 2.32 |
| webrtc_moderate | 2.97 | 2.64 | 2.33 | 1.94 |
| rnnoise_agc_after | 3.19 | 2.86 | 2.62 | 2.30 |
| dfn3 | 3.01 | 3.14 | 3.08 | 2.89 |
| dfn3_att30 | 2.99 | 3.03 | 2.94 | 2.76 |

By noise (4 SNRs, 4 voices): DNSMOS OVRL / residual noise against the voice (dB).

| variant | fan | keyboard | mouse clicks | street | children | dog | babble |
|---|---|---|---|---|---|---|---|
| input | 1.85 / -9.8 | 2.11 / -9.7 | 2.90 / -10.8 | 2.45 / -8.2 | 1.77 / -9.6 | 2.47 / -9.9 | 1.58 / -9.8 |
| product | 2.57 / -43.0 | 2.60 / -12.7 | 3.18 / -8.1 | 3.05 / -32.1 | 2.76 / -27.7 | 2.74 / -9.6 | 2.42 / -30.2 |
| webrtc_moderate | 2.37 / -14.2 | 2.31 / -6.4 | 3.08 / -8.1 | 2.67 / -11.4 | 2.31 / -10.4 | 2.55 / -5.3 | 2.02 / -11.6 |
| rnnoise_agc_after | 2.56 / -42.4 | 2.61 / -11.5 | 3.18 / -8.3 | 3.04 / -29.7 | 2.71 / -15.8 | 2.72 / -8.6 | 2.38 / -21.5 |
| dfn3 | 2.97 / -44.0 | 2.98 / -69.8 | 3.13 / -65.6 | 3.09 / -55.9 | 3.03 / -31.6 | 3.11 / -41.6 | 2.88 / -26.6 |
| dfn3_att30 | 2.96 / -28.5 | 2.71 / -29.4 | 3.12 / -30.0 | 2.98 / -29.5 | 2.95 / -26.5 | 2.97 / -27.4 | 2.82 / -20.3 |

Reading: RNNoise removes stationary noise (fan, street, crowd) very well but leaves keyboards,
mouse clicks and dogs almost untouched (residual 8 to 13 dB under the voice, as in the input).
WebRTC's suppressor is weaker everywhere and its stronger levels damage clean voice (PESQ-WB
3.74 → 3.19). DeepFilterNet removes the transient noises too (keyboard 70 dB under the voice)
and holds the voice better at 10 dB SNR and below, but it costs a clean voice 0.76 PESQ-WB and
0.21 SIG and cuts onsets in keyboard and click noise (onset loss 17 dB there; 6.5 dB with the
30 dB limit). By voice, every suppressor does worst on fr_female (DFN OVRL 2.73, RNNoise 2.66).

### Where the chain's onset loss comes from

Each stage alone on clean speech and on fan noise at 10 dB (4 voices):

| stages | latency ms | clean: onset loss dB / cut % | fan 10 dB: onset loss dB / cut % | fan 10 dB: PESQ-WB |
|---|---|---|---|---|
| high-pass only | 1.8 | 0.64 / 0 | -7.60 / 0 | 1.18 |
| + echo canceller | 9.8 | 0.64 / 0 | -7.60 / 0 | 1.18 |
| high-pass + AGC2 | 1.8 | -1.05 / 0 | -7.60 / 0 | 1.20 |
| high-pass + RNNoise | 11.7 | 5.95 / 32.5 | 14.47 / 71.1 | 1.54 |
| high-pass + echo canceller + RNNoise | 19.7 | 1.14 / 7.5 | 17.30 / 79.2 | 1.53 |
| product (all of them) | 19.7 | -0.87 / 10.0 | 13.06 / 51.4 | 1.55 |

RNNoise is the stage that eats word starts; the echo canceller (sonora's AEC3) adds 8 ms of
latency on its own, RNNoise 10 ms.

### Automatic gain

Speech at -42, -36, -26 and -16 dBFS over a fan at -62 dBFS (4 voices each).

| variant | output level at -42 / -36 / -26 / -16 dBFS in | spread dB | onset loss dB at -42 / -16 | gain wobble dB at -42 | PESQ-WB at -42 / -16 | residual dBFS at -42 |
|---|---|---|---|---|---|---|
| input | -41.9 / -36.0 / -26.0 / -16.0 | 26 | -2.7 / 0.0 | 2.94 | 1.74 / 4.04 | -61.9 |
| product (AGC2 before RNNoise) | -26.6 / -25.6 / -22.5 / -16.2 | 10.4 | 13.0 / 10.2 | 3.68 | 2.26 / 3.45 | -78.8 |
| rnnoise_agc_after | -26.0 / -25.5 / -22.4 / -16.2 | 9.8 | 9.4 / 1.8 | 2.60 | 2.30 / 3.51 | -75.6 |
| agc_slow (3 dB/s) | -26.6 / -25.4 / -21.4 / -15.4 | 11.2 | 13.0 / 10.2 | 3.67 | 2.26 / 3.43 | -78.8 |
| agc_slow_after | -26.1 / -25.3 / -21.3 / -15.4 | 10.7 | 9.4 / 1.8 | 2.58 | 2.30 / 3.49 | -75.6 |
| agc_off | -43.5 / -37.5 / -27.5 / -17.5 | 26 | 9.4 / 6.8 | 2.56 | 2.33 / 3.49 | -93.4 |
| streamer_enhancement | -34.6 / -28.6 / -19.4 / -14.4 | 20.2 | 8.3 / 1.3 | 2.76 | 2.13 / 2.90 | -83.9 |

AGC2 does not pump (its wobble equals the no-AGC case once it runs after RNNoise) and a slower
adaptation changes nothing measurable. Ahead of RNNoise it lifts the room noise too, and RNNoise
then judges more word starts to be noise. The voice enhancement (compressor) levels far less
(20 dB spread) and costs 0.5 PESQ-WB on loud voices.

### Gate

Microphone gate after the default chain (4 voices; floor: a fan at -65 dBFS; keyboard and fan at
15 dB SNR). `threshold_*` is the desktop's manual sensitivity (hard cut, 250 ms hold), `smooth_*`
a prototype with a 5 ms fade-in, 60 ms fade-out, 300 ms hold, and optionally 20 ms of look-ahead.

| condition / variant | onset loss dB | onsets cut % | offset loss dB | offsets cut % | residual dBFS | latency ms |
|---|---|---|---|---|---|---|
| floor / automatic (default) | 10.9 | 55.0 | -0.45 | 0 | -84.9 | 19.7 |
| floor / automatic + Opus DTX | 13.7 | 55.0 | -9.49 | 0 | -86.0 | 80.8 |
| floor / threshold -50 | 12.8 | 55.0 | 7.29 | 25.0 | -96.6 | 19.7 |
| floor / threshold -40 | 12.8 | 60.3 | 7.29 | 25.0 | -99.8 | 19.7 |
| floor / smooth -50, look-ahead | 12.8 | 55.0 | 7.29 | 25.0 | -95.3 | 39.7 |
| fan 15 / automatic | 11.8 | 40.6 | 1.46 | 8.1 | -76.9 | 19.7 |
| fan 15 / threshold -50 | 12.6 | 43.3 | 7.55 | 33.1 | -97.9 | 19.7 |
| fan 15 / smooth -50, look-ahead | 12.6 | 43.3 | 7.55 | 33.1 | -97.6 | 39.7 |
| keyboard 15 / automatic | 0.2 | 13.1 | 10.77 | 55.3 | -41.0 | 19.7 |
| keyboard 15 / threshold -50 | 0.2 | 13.1 | 10.77 | 55.3 | -41.0 | 19.7 |

A gate after RNNoise cannot cut more onsets than RNNoise already did, so look-ahead buys
nothing; what the threshold gates add is cut word ends (a quarter to a third of them), and
fades do not help because the gate closes on quiet word endings RNNoise has already lowered.
Over keyboard noise no gate closes at all (the keys keep it open). The default (no gate) is
right; the gate is only for people who want it.

### Echo cancellation

Far end alone for 12 s (echo 6 dB under the near voice's level, 30 ms device delay, 0.3 s
room), then 12 s of double talk; two scenes.

| variant | ERLE far end alone, dB (scene 1 / 2) | double talk PESQ-WB | double talk STOI | double talk SIG |
|---|---|---|---|---|
| input | 0 | 1.65 | 0.91 | 3.14 |
| product (delay hint 40 ms) | 68.8 / 73.1 | 1.68 | 0.83 | 2.98 |
| delay hint 0 ms | 74.3 / 24.2 | 1.64 | 0.81 | 2.93 |
| delay hint 150 ms | 53.6 / 24.2 | 1.68 | 0.82 | 2.89 |
| WebRTC suppressor instead of RNNoise | 32.8 / 32.0 | 1.55 | 0.82 | 2.90 |
| echo canceller off | -3.6 / -10.4 | 1.69 | 0.88 | 3.56 |

RNNoise contributes much of the far-end-alone suppression (with WebRTC's suppressor it is 32 dB).
During double talk the canceller lowers the near voice (STOI 0.91 → 0.83), as AEC3 does.

### Reverberation

RT60 0.6 s, fan at 25 dB SNR, scored against the dry voice: DNSMOS OVRL input 1.19, no
suppressor 1.36, WebRTC 2.02, RNNoise 2.12, DFN3 2.36, DFN3 limited 2.45 (SIG 2.82, P.808 3.36).
None really dereverberates (PESQ-WB stays 1.15 to 1.25); DFN3 removes the most tail.

### Opus

Clean voice after the default chain, perfect network, scored against what was encoded.

| variant | PESQ-WB | STOI | SIG | OVRL | P.808 | HF balance dB | kbit/s sent | encoder µs per 10 ms |
|---|---|---|---|---|---|---|---|---|
| 24 kbit/s | 3.97 | 0.96 | 3.64 | 3.37 | 3.74 | -18.1 | 15.2 | 227 |
| 32 kbit/s (product) | 4.07 | 0.96 | 3.66 | 3.41 | 3.79 | -0.6 | 21.2 | 227 |
| 32, complexity 10 | 4.07 | 0.96 | 3.66 | 3.41 | 3.79 | -0.6 | 21.2 | 225 |
| 32, full band forced | 4.07 | 0.96 | 3.66 | 3.41 | 3.79 | -0.6 | 21.2 | |
| 40 kbit/s | 4.15 | 0.97 | 3.68 | 3.43 | 3.82 | -0.2 | 26.3 | |
| 48 kbit/s | 4.19 | 0.97 | 3.67 | 3.42 | 3.85 | -0.1 | 31.3 | |
| 64 kbit/s | 4.22 | 0.97 | 3.67 | 3.40 | 3.85 | -0.1 | 41.4 | 241 |
| 64, application Audio | 4.27 | 0.97 | 3.67 | 3.42 | 3.87 | -0.1 | 41.4 | |
| 96 kbit/s | 4.24 | 0.97 | 3.68 | 3.43 | 3.87 | -0.1 | 62.0 | 244 |
| 32, FEC off | 4.14 | 0.97 | 3.66 | 3.39 | 3.79 | -0.1 | 21.6 | |
| 32, FEC planned for 20 % | 4.01 | 0.96 | 3.65 | 3.40 | 3.77 | -0.6 | 21.2 | |
| 32, DTX off | 4.26 | 0.99 | 3.67 | 3.42 | 3.83 | -0.9 | 23.3 | |
| 64 + DRED 500 ms | | | | | | | | 316 |

libopus 1.6.1's default complexity is already 9, and 10 changes nothing at 32 kbit/s. With fan
noise at 20 dB the ranking is the same (48 kbit/s 4.23, 64 kbit/s 4.25, DTX off 4.41 against
4.17). DTX removes 0.19 PESQ-WB and 0.03 STOI on clean voice because its voice detector starts
the first frames of a word late (onset loss +2.8 dB in the gate suite).

### Packet loss and jitter

4 clean voices after the default chain, scored against what was encoded. PESQ-WB with 20 ms of
jitter (60 ms in parentheses):

| variant | no loss | 5 % random | 10 % random | 20 % random | 5 % bursts | 10 % bursts | 20 % bursts |
|---|---|---|---|---|---|---|---|
| product | 3.87 (3.55) | 3.77 (3.28) | 3.29 (3.05) | 2.69 (2.33) | 3.09 (2.64) | 2.51 (2.31) | 1.77 (1.72) |
| deep PLC (decoder complexity 5) | 3.88 (3.59) | 3.74 (3.28) | 3.38 (3.17) | 2.80 (2.60) | 3.24 (2.69) | 2.59 (2.45) | 1.91 (1.88) |
| deep PLC + NoLACE (complexity 7) | 3.94 (3.72) | 3.78 (3.30) | 3.42 (3.20) | 2.83 (2.63) | 3.26 (2.74) | 2.61 (2.49) | 1.96 (1.89) |
| FEC for 20 % + deep PLC | 3.85 (3.61) | 3.76 (3.29) | 3.41 (3.24) | 2.87 (2.63) | 3.19 (2.72) | 2.61 (2.46) | 1.94 (1.88) |
| 48 kbit/s + deep PLC | 4.07 (3.83) | 3.92 (3.45) | 3.57 (3.36) | 2.99 (2.75) | 3.37 (2.83) | 2.72 (2.49) | 2.03 (1.93) |
| 64 kbit/s + DRED + deep PLC | 4.08 (3.77) | 3.97 (3.53) | 3.66 (3.53) | 3.15 (3.05) | 3.40 (2.86) | 2.77 (2.65) | 2.08 (2.04) |

Holes per minute (20 ms jitter):

| variant | no loss | 10 % random | 20 % random | 5 % bursts | 10 % bursts | 20 % bursts |
|---|---|---|---|---|---|---|
| product | 0.8 | 2.3 | 5.0 | 6.7 | 14.6 | 34.1 |
| deep PLC | 0.8 | 1.6 | 2.1 | 1.1 | 6.2 | 19.7 |
| 64 kbit/s + DRED + deep PLC | 0.8 | 0.8 | 2.4 | 1.1 | 6.7 | 18.0 |

No variant adds clicks (0 to 2.7 extra per minute, the detector's floor). DNSMOS barely moves
with loss (3.41 → 3.29 at 20 % bursts), so PESQ-WB and holes are the measures to read here.
Latency from sender to speaker, chain excluded: 84 ms with 20 ms jitter, 145 ms with 60 ms (the
jitter buffer's target follows the measured jitter). DRED rebuilt 399 and 640 lost frames that
FEC could not.

Clock drift (sender 300 ppm fast or slow, 5 or 40 ms jitter): no clicks, no holes beyond 0.8 per
minute, PESQ-WB 3.87 to 4.06: steering works.

### Mixing and resampling

| scene | plain clipping | `PeakLimiter` (product) | look-ahead 1.5 ms prototype |
|---|---|---|---|
| 2 loud voices, 100 % (peak +6.4 dBFS) | -26.0 dB | -27.4 dB | -28.1 dB |
| 3 loud voices, 200 % (peak +13 dBFS) | -16.3 dB | -23.1 dB | -24.7 dB |
| 4 loud voices, 150 % (peak +10.6 dBFS) | -19.5 dB | -24.4 dB | -25.8 dB |

(distortion: what a gain varying every 20 ms cannot explain, against the output; lower is
cleaner. The product limiter costs 1.9 µs per 10 ms, the prototype 14 µs.)

| resampler (as the engine builds it) | THD+N at 1 / 6 / 12 / 18 kHz | µs per 10 ms |
|---|---|---|
| capture 44.1 → 48 kHz, sinc | -136 / -135 / -134 / -135 dB | 28 |
| playback 48 → 44.1 kHz, sinc (23 kHz tone: alias -138 dB) | -133 / -136 / -137 / -136 dB | 28 |
| headset 16 → 48 kHz, sinc | -133 / -136 dB at 1 / 6 kHz | 27 |
| drift steering, cubic, ratio 1.001 or 1.005 | -114 / -51 / -27 / -12 dB (-2.5 dB at 18 kHz) | 2 |
| drift steering, sinc, ratio 1.001 | -136 / -136 / -136 / -136 dB | 26 |

The cubic steering only distorts while the ratio differs from 1 (outside its dead band); speech
has little energy at 12 kHz, so the error is some 50 dB under the voice, but it is the one
measurable "sizzle" source in the receive path.

### CPU and size

Per 10 ms frame on one thread (Ryzen 7 9800X3D):

| stage | mean µs | p99 µs | share of one core |
|---|---|---|---|
| chain: high-pass only | 14 | 21 | 0.1 % |
| chain: + echo canceller | 43 | 63 | 0.4 % |
| chain: + echo canceller + AGC2 | 58 | 80 | 0.6 % |
| chain: product (with RNNoise) | 86 | 115 | 0.9 % |
| chain: WebRTC suppressor instead | 64 | 91 | 0.6 % |
| Opus encoder 32 kbit/s | 227 | | 2.3 % |
| Opus encoder 64 kbit/s + DRED | 316 | | 3.2 % |
| one received voice, decoder complexity 0 (10 % loss) | 37 | max 123 | 0.4 % |
| one received voice, complexity 5 (deep PLC) | 124 | max 3 876 | 1.2 % |
| one received voice, complexity 6 (LACE) | 94 | max 3 435 | 0.9 % |
| one received voice, complexity 7 (NoLACE) | 314 | max 3 965 | 3.1 % |
| DeepFilterNet 3, native (tract) | 390 to 440 | 1 140 to 1 430 | 4 % |
| DeepFilterNet 3, WebAssembly SIMD (Node WASI) | 1 200 to 1 260 | 2 450 to 2 610 | 12 % |

RNNoise alone is about 27 µs per frame (product minus the chain without it); its weights are
85 KB. DeepFilterNet 3's model is 7.6 MB (tar.gz of ONNX), its WebAssembly build with tract
21.5 MB, its algorithmic latency 30 ms (RNNoise: 10 ms). A concealed frame with deep PLC costs
up to 3.9 ms, which a 16-voice mix losing packets on several voices at once could feel; NoLACE
costs 3 % of a core per voice all the time.

## DeepFilterNet: can it ship?

- **Licence**: libDF is MIT or Apache-2.0, every crate in its graph is under a licence
  `deny.toml` allows; the model weights ship with the repository under the same terms.
- **`cargo deny`: fails today.** libDF is not on crates.io in its tract version (crates.io has
  only 0.2.5, from 2022): it is a git dependency, which `deny.toml` refuses. It only builds with
  tract 0.21.4 (later 0.21 releases changed the API it uses), and tract-nnef 0.21.4 carries
  RUSTSEC-2026-0217 (integer overflow in the NNEF parser on model load) plus `time` 0.3.41 with
  RUSTSEC-2026-0009. Shipping it means vendoring libDF (as `vendor/str0m`) and porting it to a
  current tract, then an ADR.
- **Desktop**: affordable (4 % of a core), adds 30 ms of latency, 7.6 MB of model.
- **Web**: possible within the current CSP (`'wasm-unsafe-eval'` already allows WebAssembly in an
  AudioWorklet), but the worklet would have to finish each 10 ms hop in 1.2 ms on average (2.6 ms
  p99) on a fast desktop CPU, several times that on a phone or low-end laptop, and the page would
  load 21.5 MB (or a smaller ONNX runtime plus the 7.6 MB model). Not a default for the web.
- **Other options looked at**: GTCRN (bundled by `@sapphi-red/web-noise-suppressor`, MIT, tiny)
  runs at 16 kHz only, so it would cut the voice to 8 kHz; RNNoise's newer 2024 model (rnnoise
  0.2) is not in nnnoiseless 0.5; NSNet2 is 16 kHz too. None was measured here.

## Recommendation

Each change with the gain measured above and its cost. "Desktop" means `mellow-media`, "web"
the browser client; nothing is changed by this bench.

| # | Change | Gain measured | Cost | Applies to |
|---|---|---|---|---|
| 1 | Run the automatic gain after RNNoise (a second `sonora` instance with only AGC2, as `lab.rs` does) | Onset loss of a quiet voice 13.0 → 9.4 dB, of a loud one 10.2 → 1.8 dB; gain wobble 3.7 → 2.6 dB; PESQ-WB +0.04 to +0.06 | Residual noise 3 dB higher (-79 → -76 dBFS, still inaudible); a few µs | Desktop now. Web: Chrome's AGC runs before the RNNoise worklet, so the web would need its own gain after it (its compressor, or AGC off plus a gain stage) |
| 2 | Opus 48 kbit/s instead of 32 | PESQ-WB +0.12 on clean voice, +0.06 in noise, more robust under loss (20 % random: 2.80 → 2.99 with deep PLC) | 31 instead of 21 kbit/s sent per speaker (VBR, DTX); same CPU | Both: desktop sets its encoder; the web needs the server's answer to carry `maxaveragebitrate` (below) |
| 3 | Decoder complexity 5 (deep PLC) | Under loss PESQ-WB -0.03 to +0.27 (+0.1 typical), holes halved in bursts; nothing changes without loss | 124 µs per received voice per 10 ms while losing, up to 3.9 ms for one concealed frame | Desktop (libopus with deep PLC: the `dred` or `osce` feature of `opusic-sys`, which also adds the neural models, a few MB, to the binary) |
| 4 | Evaluate DTX off by ear | PESQ-WB +0.19, STOI +0.03, onsets +2.8 dB kept | +10 % bitrate on these clips, a steady 50 packets/s per participant through the server | Both (SDP `usedtx` for the web, encoder flag for the desktop); listen first |
| 5 | Drift steering with sinc instead of cubic | Removes the -27 dB (12 kHz) / -12 dB (18 kHz) distortion while steering | 26 instead of 2 µs per voice per 10 ms (16 voices: 0.4 ms per 10 ms) | Desktop |
| 6 | Use the device's real output latency for the echo canceller's delay hint (cpal timestamps) instead of a fixed 20 ms | A wrong hint cost 49 dB of echo suppression in one scene | Small engine change | Desktop |
| 7 | DeepFilterNet 3 as an opt-in "maximum" suppressor | Noisy conditions: OVRL 2.76 → 3.03 (0 dB SNR: 2.32 → 2.89), keyboard and clicks gone, PESQ-WB +0.16 (+0.23 limited to 30 dB) | Clean voice PESQ-WB -0.76, SIG -0.21; +30 ms; 4 % of a core; 7.6 MB; vendoring and porting libDF to pass `cargo deny`; an ADR | Desktop first; web only for fast machines |
| 8 | DRED at 64 kbit/s | Heavy loss: 20 % random PESQ-WB 2.69 → 3.15 | +40 % encoder CPU, 41 kbit/s sent, desktop-to-desktop only (browsers do not decode DRED) | Desktop, later |

Not worth changing, by the numbers: Opus complexity (9 is libopus's default and 10 is identical),
forcing full band (32 kbit/s is already full band), FEC planned for 20 % instead of 10 % (no clear
gain), a slower AGC (identical), the gate prototypes (no gain over the current gate), the output
limiter (look-ahead gains 1.5 dB), the device resamplers (already -133 dB), WebRTC's suppressor
at any level (worse than RNNoise everywhere).

### What the server needs for a bitrate per voice channel

Not implemented. The SFU (`crates/mellow-server/src/voice/media.rs`, `answer_offer`) answers each
offer with `str0m`'s `FormatParams` for Opus (`minptime`, `useinbandfec=1`, `usedtx=1`). Chrome
takes its Opus target from the remote description's `a=fmtp` `maxaveragebitrate`; `str0m`'s
`FormatParams` has no field for it (`vendor/str0m/src/format/format_params.rs`). A per-channel
bitrate would need:

1. a bitrate on the voice channel (a migration, the protocol DTO, the admin or channel settings,
   bounded for instance to 24 to 128 kbit/s);
2. `maxaveragebitrate` written into the answer: a field added to the vendored `str0m`'s
   `FormatParams` and its SDP serialisation, or the answer's Opus `a=fmtp` line extended before
   it is sent; and `usedtx` from the same setting if DTX becomes one;
3. the desktop told the channel's bitrate (in the join answer or the voice state) and setting
   `VoiceEncoder`'s bitrate from it instead of the constant;
4. the SFU's packet-size bound left as it is (it already allows Opus's 510 kbit/s maximum), and
   the bandwidth per participant (`media.rs` allows 800 kbit/s) checked against 16 voices at the
   chosen rate.

## Listening page

`listen.py` builds `index.html` and its WAV files (48 kHz, 13.5 s excerpts, all at -26 LUFS
integrated per ITU-R BS.1770, aligned in time): seven noise conditions with every suppressor,
the gate on keyboard noise, a very quiet voice through the automatic gain, two network
conditions with deep PLC and DRED, and Opus bitrates and DTX. Switching versions keeps the play
position; a blind mode shuffles the versions and hides names and numbers until revealed. The
page is generated next to the data, never committed.

## Limits

- Speech comes from four speakers; two sources are band-limited (fr_male MP3 near 16 kHz,
  fr_female 44.1 kHz). Noises come one recording per kind.
- DNSMOS and PESQ are models of listeners, PESQ stops at 8 kHz; the page is the arbiter.
- The network model has no correlated delay spikes or reordering bursts beyond the Gaussian
  jitter; the jitter buffer was measured as it is, not tuned.
- DRED is decoded from the first later packet that arrived; the desktop's jitter buffer would
  need to expose later packets to do the same (the bench follows its decisions from outside).
- The DeepFilterNet path runs before the echo canceller, not in the chain's suppressor slot.
- CPU figures come from one fast desktop CPU; scale them for laptops and phones.

## Iteration 2: fidelity first

The owner's verdict after listening to the first page: the chains it recommended "destroy the
voice and add cuts and parasitic noise". Iteration 2 ranks every chain first on how close it
stays to the clean voice, then on the noise left. DNSMOS is still computed but no longer ranks.

### Measures added

`tools/voice-bench/metrics.py`; every chain is scored against the clean reference.

- **Coherent SDR**: signal-to-distortion ratio from the magnitude-squared coherence between the
  clean voice and the output (21 ms segments, 100 Hz to 12 kHz, weighted by the voice's
  spectrum). It ignores a fixed filter's phase (the 80 Hz high-pass, WebRTC's band split), which
  wrecks SI-SDR without being heard: the high-pass alone scores -1.6 dB SI-SDR but 25.8 dB
  coherent SDR on a clean voice. It falls with noise left in, a gain moving inside words, and
  any nonlinear distortion. SI-SDR (1 s blocks, above 250 Hz) is kept in the tables for
  reference only.
- **Cut speech**: the share of 50 ms speech segments whose gain falls more than 6 dB under the
  clip's median gain (above 150 Hz), and the mean energy so lost.
- **Octave spectrum**: the long-term spectrum of the voice, output against reference, per
  octave band from 63 Hz to 16 kHz, with the 250 Hz to 4 kHz mean removed (positive: too much).
  The RMS over 125 Hz to 8 kHz is the spectral deviation.
- **Hiss**: the 4 to 16 kHz level in the silences between words (dBFS).
- **Pops**: 5 ms bursts in 60 to 200 Hz at least 15 dB over the surrounding 200 ms, beyond the
  reference's.

The **fidelity index** ranks chains by the mean of their rank (1 best, 0 worst) on coherent
SDR, PESQ-WB, STOI and cut speech. Conditions: 4 voices, clean and 7 noises at 20, 10 and 5 dB
(88 clips per chain).

### New variants in the bench

Behind `voice-lab` only (`lab.rs`), with tests:

- `GainShaping::DryMix`: RNNoise's output mixed with its own input delayed 10 ms to line up,
  `(1 - dry) x RNNoise + dry x input`: noise is lowered by at most `-20 log10(dry)` dB and the
  voice keeps its level (an attenuation limit). Wet 30 % is a 3 dB limit.
- `GainShaping::Spectral`: RNNoise's gain per FFT bin (its output against its input, 20 ms
  frames) applied to the input with a floor per band, an instant attack and a slow release, and
  optionally the largest gain of the next two frames (look-ahead) so word starts open early.
- `PostStages`: a second-order Butterworth high-pass (no bump), a de-esser (a 7 kHz band-pass
  side chain against the whole signal, up to 6 dB of cut), and a fixed gain followed by a 1.5 ms
  look-ahead limiter.
- `is_processing_at_48_kilohertz`: WebRTC's processing at 48 kHz inside instead of `sonora`'s
  default 32 kHz.
- DeepFilterNet 3 with its own attenuation limit (6, 10, 15, 20 dB).

### Stage A: limiting the suppressor

All chains run the automatic gain after RNNoise (as the branch `feat/voice-quality` now does)
unless named `product`. Sorted by fidelity index; all 88 clips.

| chain | fidelity index | coherent SDR dB | PESQ-WB | STOI | cut speech % | onset loss dB | residual noise re voice dB | 8 kHz octave dB | latency ms |
|---|---|---|---|---|---|---|---|---|---|
| DFN3, limit 6 dB | 0.72 | 7.38 | 1.72 | 0.84 | 0.09 | -2.99 | -14.3 | +1.16 | 9.8 + 30 |
| RNNoise, limit 10 dB | 0.71 | 7.93 | 1.75 | 0.84 | 1.66 | -1.65 | -15.8 | +0.02 | 19.7 |
| RNNoise, limit 6 dB | 0.69 | 7.90 | 1.70 | 0.84 | 0.19 | -2.93 | -13.8 | +0.10 | 19.7 |
| DFN3, limit 10 dB | 0.66 | 6.92 | 1.80 | 0.84 | 1.30 | -1.56 | -17.2 | +1.53 | 9.8 + 30 |
| RNNoise, limit 15 dB | 0.64 | 7.55 | 1.80 | 0.84 | 3.13 | -0.34 | -17.8 | -0.03 | 19.7 |
| RNNoise, floor 10 dB per band | 0.64 | 7.82 | 1.78 | 0.84 | 2.78 | -1.12 | -16.3 | -0.08 | 29.8 |
| RNNoise, wet 30 % (3 dB) | 0.56 | 7.72 | 1.65 | 0.83 | 0.00 | -3.90 | -12.2 | +0.16 | 19.8 |
| input (nothing) | 0.53 | 20.20 | 1.59 | 0.83 | 0.10 | -4.89 | -14.7 | +0.39 | 0 |
| RNNoise, smoothed + look-ahead, floor 10 dB | 0.53 | 7.73 | 1.69 | 0.83 | 1.65 | -1.67 | -16.0 | +0.09 | 49.8 |
| RNNoise, limit 20 dB | 0.52 | 6.98 | 1.82 | 0.84 | 4.31 | 0.92 | -19.3 | -0.01 | 19.7 |
| DFN3, limit 15 dB | 0.51 | 6.12 | 1.89 | 0.84 | 4.33 | 0.08 | -20.9 | +1.78 | 9.8 + 30 |
| **product** (RNNoise full, AGC before) | 0.46 | 8.99 | 1.78 | 0.83 | **8.30** | **7.21** | -27.7 | -0.06 | 19.7 |
| WebRTC suppressor, low | 0.46 | 8.20 | 1.68 | 0.82 | 0.45 | -3.27 | -13.0 | +0.54 | 15.7 |
| no suppressor | 0.36 | 7.27 | 1.59 | 0.82 | 0.10 | -4.99 | -10.5 | +0.34 | 9.8 |
| AGC after, RNNoise full (`feat/voice-quality`) | 0.28 | 6.01 | 1.79 | 0.83 | 8.26 | 5.80 | -24.6 | +0.04 | 19.7 |
| DFN3, no limit | 0.24 | 5.02 | 1.90 | 0.82 | 15.18 | 7.67 | -51.7 | +2.20 | 9.8 + 30 |

Clean voice only (what a chain does when there is nothing to remove):

| chain | coherent SDR dB | PESQ-WB | STOI | cut speech % |
|---|---|---|---|---|
| RNNoise, limit 6 dB | 6.85 | 4.05 | 0.99 | 0.00 |
| RNNoise, limit 10 dB | 6.81 | 4.03 | 0.98 | 0.15 |
| RNNoise, limit 15 dB | 6.80 | 4.00 | 0.98 | 0.44 |
| product | 6.80 | 3.83 | 0.97 | 1.81 |
| DFN3, limit 6 / 10 / 15 dB | 7.21 / 6.69 / 6.52 | 3.87 / 3.73 / 3.48 | 0.98 / 0.97 / 0.95 | 0.00 / 3.25 / 6.35 |

Reading:

- Full RNNoise cuts 8 % of the speech segments by more than 6 dB and the start of words by
  7 dB: those are the cuts the owner hears. Limiting it to 10 dB brings cut speech to 1.7 %
  (0.15 % on a clean voice), word starts to no loss, and PESQ-WB on a clean voice from 3.83 to
  4.03, while still lowering noise by 10 dB (residual 16 dB under the voice instead of 28).
- The plain mix beats every spectral prototype: per-band floors, smoothed gains and look-ahead
  bring nothing measurable over it and add 10 to 30 ms.
- DeepFilterNet, even limited, raises the 8 kHz octave by 1.2 to 2.2 dB (a brighter, more
  sibilant voice), costs a clean voice 0.2 to 0.6 PESQ-WB, and 30 ms; not the default.
- Every chain with AGC2 sits near 7 to 9 dB of coherent SDR: stage B shows why.

### Stage B: around RNNoise limited to 10 dB

| chain | fidelity index | coherent SDR dB (clean) | PESQ-WB (clean) | cut speech % (clean) | residual re voice dB | hiss dBFS | 63 / 125 Hz, 8 / 16 kHz octaves dB |
|---|---|---|---|---|---|---|---|
| AGC2 as the desktop sets it | 0.74 | 7.93 (6.81) | 1.75 (4.03) | 1.66 (0.15) | -15.8 | -56.2 | -8.5 / -0.3, +0.0 / -1.8 |
| AGC2 capped at 12 dB of gain | 0.72 | 13.06 (16.65) | 1.72 (3.99) | 1.67 (0.15) | -18.3 | -59.9 | -8.0 / -0.3, -0.1 / -1.8 |
| no automatic gain (limiter only) | 0.71 | 15.77 (22.77) | 1.71 (4.00) | 1.70 (0.23) | -19.8 | -63.1 | -7.9 / -0.2, +0.0 / -1.7 |
| AGC2 slow (3 dB/s) | 0.68 | 6.61 (5.33) | 1.76 (4.04) | 1.63 (0.15) | -15.2 | -54.6 | |
| fixed +6 dB and limiter | 0.66 | 15.38 (21.92) | 1.71 (3.99) | 1.70 (0.23) | -20.0 | -57.4 | |
| high-pass 90 Hz added | 0.64 | 7.43 (6.49) | 1.76 (4.01) | 1.68 (0.15) | -15.9 | -56.2 | -11.6 / -1.1, +0.1 / -1.8 |
| de-esser | 0.59 | 7.87 (6.73) | 1.75 (4.02) | 1.78 (0.28) | -16.0 | -56.7 | -8.4 / -0.2, **-1.4** / -2.1 |
| manual gate -50 dB | 0.28 | 7.93 (6.81) | 1.69 (3.61) | **4.08 (8.96)** | -16.0 | -56.3 | |
| manual gate -50 dB with fades | 0.38 | 7.93 (6.81) | 1.71 (3.70) | 3.43 (7.93) | -16.0 | -56.3 | |

- **AGC2 is the distortion.** With the desktop's settings it moves its gain inside words: on a
  clean voice at the nominal level coherent SDR falls from 22.8 dB (no AGC) to 6.8 dB, and its
  peaks reach 0 dBFS (0.014 % of samples above -1 dBFS: brief saturation). Capping its gain at
  12 dB (initial 6 dB) keeps 16.7 dB on a clean voice and 13.1 dB overall. The slower variant
  does not help; `headroom_db` changed nothing in `sonora`.
- Levels with RNNoise limited to 10 dB (speech at -42 / -36 / -26 / -16 dBFS in): AGC2 as set
  today gives -26.1 / -25.4 / -22.4 / -16.2 (9.8 dB spread) but only 6.1 dB coherent SDR at
  -26 dBFS; capped at 12 dB, -31.9 / -26.5 / -25.1 / -17.2 (14.7 dB spread) at 14.7 to
  16.4 dB everywhere; a fixed +6 dB, -37.5 / -31.5 / -21.6 / -13.3 (24 dB spread, no levelling).
  Capped AGC2 is the compromise: a quiet voice still comes up 10 dB.
- **Bass and treble are already right.** With RNNoise limited and AGC2 capped, every octave
  from 125 Hz to 8 kHz is within 0.3 dB of the clean voice. Two deviations are by design or
  harmless: -8 dB in the 63 Hz octave (WebRTC's high-pass removing rumble under 60 Hz; a 40 Hz
  tone comes out 44 dB down, 60 Hz 0.5 dB down) and -1.8 dB at 16 kHz (`sonora` processes at
  32 kHz inside, so nothing passes above about 14 kHz). A de-esser has nothing to correct: it
  only dulls the voice (-1.4 dB at 8 kHz) and lowers fidelity. An extra 90 Hz high-pass thins
  the voice (-1.1 dB at 125 Hz) and adds pops.
- **The manual gate cuts words** (9 % of a clean voice's speech segments); fades barely help (8 %).
  Automatic sensitivity (no gate) stays the default.
- Processing at 48 kHz inside `sonora` keeps the top octave (-0.6 dB at 16 kHz) but costs a clean
  voice 0.5 PESQ-WB (3.99 → 3.49): WebRTC's three-band split at 48 kHz is worse than the
  missing 14 to 20 kHz. Rejected.

### Stage C: the recommended chain through Opus

Perfect network, scored against the clean voice; all 88 clips (clean voice in parentheses).

| chain | coherent SDR dB | PESQ-WB | STOI | cut speech % | residual re voice dB | hiss dBFS | 4 / 8 kHz octaves dB |
|---|---|---|---|---|---|---|---|
| **current**: RNNoise full, AGC2, Opus 32 kbit/s with DTX | 2.90 (-1.18) | 1.74 (3.36) | 0.82 (0.92) | 11.55 (7.25) | -29.0 | -71.1 | -1.9 / -1.3 |
| recommended chain alone (before Opus) | 13.06 (16.65) | 1.72 (3.99) | 0.84 (0.98) | 1.67 (0.15) | -18.3 | -59.9 | -0.0 / -0.1 |
| **recommended**, Opus 64 kbit/s, DTX off | 11.99 (15.55) | 1.74 (3.89) | 0.84 (0.98) | 2.03 (0.44) | -18.6 | -61.6 | -1.2 / -1.2 |
| recommended, Opus 48 kbit/s, DTX off | 11.85 (15.30) | 1.74 (3.85) | 0.83 (0.98) | 2.11 (0.36) | -18.7 | -61.9 | -1.3 / -1.1 |
| recommended, Opus 32 kbit/s, DTX on | 8.98 (2.56) | 1.68 (3.57) | 0.82 (0.93) | 4.09 (5.11) | -18.9 | -62.2 | -1.4 / -1.3 |
| stronger: limit 15 dB, Opus 48 kbit/s, DTX off | 11.86 (15.20) | 1.78 (3.83) | 0.83 (0.97) | 3.84 (0.66) | -20.9 | -63.8 | -1.5 / -1.2 |

- **DTX is the other source of cuts.** Opus's DTX drops the quiet ends and starts of words: with
  the same chain, DTX on cuts 5.1 % of a clean voice's speech and brings coherent SDR to 2.6 dB;
  off, 0.4 % and 15.3 dB. The current end-to-end path cuts 7.3 % of a clean voice and 11.6 % of
  a noisy one; the recommended one 0.4 % and 2.0 %.
- 64 kbit/s is a little closer than 48 (PESQ-WB 3.89 against 3.85 on a clean voice); Opus
  itself lowers 4 and 8 kHz by about 1.2 dB at either rate.
- What remains of the noise is the original noise, 10 dB lower (18 to 19 dB under the voice on
  average, hiss -60 dBFS): no musical noise, no breathing floor. Clicks per minute count the
  keyboard and mouse noise still there (36 against 18 for full RNNoise); on a clean voice the
  recommended path adds none (0 to 1 per minute, the detector's floor). Pops: 3.6 to 4.2 per
  minute against 6.5 for the current chain.

### CPU

Per 10 ms, one thread, on this machine while other work ran (iteration 1's quiet figures:
chain 86 µs, Opus 32 kbit/s 227 µs, 64 kbit/s 241 µs):

| part | mean µs | p99 µs |
|---|---|---|
| current chain (RNNoise, AGC2 before) | 152 | 565 |
| RNNoise limited to 10 dB, AGC2 after | 120 | 174 |
| recommended (limit 10 dB, AGC2 capped) | 107 to 143 | 182 to 350 |
| spectral prototypes | 127 to 134 | 185 to 225 |
| Opus encoder, 64 kbit/s without DTX | 319 to 388 | |

The dry mix costs 480 multiply-adds per frame: nothing measurable. On a modest laptop core
(three to four times slower than this one), the recommended chain plus a 64 kbit/s encoder needs
about 1.2 to 1.8 ms per 10 ms (12 to 18 % of one core), real time with a wide margin.

### Recommendation (iteration 2)

**One default chain**, measured above as `recommended` with Opus 64 kbit/s and DTX off:

1. Echo canceller and high-pass as today (`sonora`, 32 kHz inside).
2. RNNoise, **limited to 10 dB**: `out = 0.684 x RNNoise + 0.316 x the frame RNNoise was given
   10 ms earlier`.
3. AGC2 **after** RNNoise, **max gain 12 dB, initial gain 6 dB** (everything else default).
4. No gate (automatic sensitivity, as today); no de-esser; no extra high-pass.
5. Opus **64 kbit/s** (48 if bandwidth matters), FEC as today, **DTX off**.

Against the current path: cut speech 11.6 % → 2.0 % (clean voice 7.3 % → 0.4 %), coherent SDR
2.9 → 12.0 dB (clean -1.2 → 15.6), PESQ-WB on a clean voice 3.36 → 3.89, word starts no longer
lowered (onset loss 9.1 → -0.5 dB). Cost: 10 dB of noise reduction instead of up to 28 dB
(residual 19 dB under the voice instead of 29), 64 instead of 21 kbit/s sent per speaker, and
50 packets per second per speaker in silence too.

**An optional "stronger suppression" setting**: the same with RNNoise limited to **15 dB**
(residual 21 dB under the voice, cut speech 3.8 %, clean voice PESQ-WB 3.83). Full RNNoise (today's
default) or DeepFilterNet stay for people who want silence at any cost.

Where each part applies:

| part | desktop | web |
|---|---|---|
| RNNoise limit (dry mix) | `processing.rs`: keep the previous input frame, mix | the worklet's output mixed with its input through a `DelayNode` matched to the worklet's delay and two `GainNode`s |
| AGC2 after RNNoise, capped at 12 dB | `processing.rs`: a second `sonora` instance (AGC2 only) after RNNoise, `max_gain_db: 12.0`, `initial_gain_db: 6.0` | Chrome's AGC runs before the worklet and cannot be capped: turn it off and level with a gain stage after the worklet, or keep it (not measured here) |
| DTX off | `codec.rs`: `set_dtx(false)` | the server's SDP answer (`usedtx=0`), which every browser follows |
| 64 kbit/s | `codec.rs` | the server's SDP answer (`maxaveragebitrate=64000`, see above) |

DTX and the bitrate are set by the server's answer for browsers (ADR-0030 chose `usedtx=1` and
names 64 kbit/s as the target): turning DTX off for everyone is an ADR-level change for the
owner to decide, with the SFU forwarding 50 packets per second per participant even in silence.

### Listening page 2

`listen.py --fidelity ...` builds `listen2/index.html` (command in [Running it
again](#running-it-again) with the flag below): eight scenes (a clean voice first, to hear that
the chain is transparent; then keyboard, fan, crowd, dogs, street, playground and a light fan),
each with the clean reference first, the noisy input, the current path, the recommended path at
64 and 48 kbit/s, the stronger setting, and the recommended chain before Opus; same loudness,
aligned, blind mode.

```bash
uv run python -I bench.py --data "$DATA" --bench ... --dfn ... --suites fidelity,fidelity_b,fidelity_c,levels,cpu2
uv run python -I listen.py --data "$DATA" --out "$DATA/../listen2" --fidelity \
  "fidelity_c:product_opus_32=Actuel;fidelity_c:recommended_opus_64_dtx_off=Recommandé;fidelity_c:recommended_opus_48_dtx_off=Recommandé 48;fidelity_c:stronger_15db_opus_48_dtx_off=Plus fort;fidelity_c:recommended=Avant Opus"
```
