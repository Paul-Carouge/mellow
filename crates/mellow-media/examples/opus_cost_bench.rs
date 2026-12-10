//! What the desktop's voice costs per frame (`tools/perf/media/README.md`): Opus encoding and
//! decoding by complexity, packet duration and FEC, on a reproducible speech-like signal, with
//! the encoder's mode and look-ahead; with `--features voice-lab`, also the processing chain per
//! 10 ms (echo canceller, RNNoise, automatic gain) and the receive side under loss and jitter,
//! through `mellow_media::lab` (the engine's own types).
//!
//! ```text
//! cargo run -p mellow-media --release --example opus_cost_bench
//! cargo run -p mellow-media --release --features voice-lab --example opus_cost_bench
//! ```

// A command-line tool: it prints its results on the terminal.
#![allow(clippy::print_stdout, clippy::print_stderr)]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "sample arithmetic and statistics on small, bounded values"
)]

use std::f32::consts::TAU;
use std::time::Instant;

use serde_json::{Value, json};

const SAMPLE_RATE: usize = 48_000;
const SECONDS: usize = 60;
/// The channel's default bit rate (`mellow_protocol::DEFAULT_VOICE_BITRATE`, ADR-0066).
const BITS_PER_SECOND: i32 = 64_000;
/// `codec.rs`'s `EXPECTED_PACKET_LOSS_PERCENT`.
const EXPECTED_PACKET_LOSS_PERCENT: i32 = 10;

type BenchResult<T> = Result<T, Box<dyn std::error::Error>>;

fn main() -> std::process::ExitCode {
    match run() {
        Ok(report) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&report).unwrap_or_default()
            );
            std::process::ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("opus_cost_bench: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// `SplitMix64`, seeded: the same signal on every machine.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        value ^ (value >> 31)
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1_u64 << 24) as f32
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound.max(1) as u64) as usize
    }
}

/// A speech-like signal: talk spurts of 1 to 3 s and pauses, syllables at about 4 a second,
/// voiced harmonics of a gliding pitch shaped by three formants, some unvoiced (noisy) syllables,
/// around -26 dBFS while talking. Not a voice, but it drives Opus's voice paths the same way.
fn speech_like_signal() -> Vec<f32> {
    let mut random = Random(42);
    let mut samples = vec![0.0_f32; SAMPLE_RATE * SECONDS];
    let formants = [(700.0_f32, 130.0_f32), (1_220.0, 170.0), (2_600.0, 250.0)];
    let mut at = 0;
    let mut phase = 0.0_f32;
    while at < samples.len() {
        let spurt = SAMPLE_RATE + (random.unit() * 2.0 * SAMPLE_RATE as f32) as usize;
        let pause = SAMPLE_RATE * 3 / 10 + (random.unit() * 0.7 * SAMPLE_RATE as f32) as usize;
        let end = (at + spurt).min(samples.len());
        let mut is_unvoiced = false;
        // Syllables of 150 to 350 ms: an irregular rhythm, so delays are found without ambiguity.
        let (mut syllable_start, mut syllable_samples) = (0, 1);
        for (offset, sample) in samples[at..end].iter_mut().enumerate() {
            if offset >= syllable_start + syllable_samples {
                syllable_start = offset;
                syllable_samples = SAMPLE_RATE * (150 + random.below(200)) / 1_000;
                is_unvoiced = random.unit() < 0.2;
            }
            let t = (at + offset) as f32 / SAMPLE_RATE as f32;
            let position = (offset - syllable_start) as f32 / syllable_samples as f32;
            let envelope = 0.5 * (1.0 - (TAU * position).cos());
            let value = if is_unvoiced {
                random.unit() - 0.5
            } else {
                let pitch = 125.0 + 30.0 * (TAU * 0.7 * t).sin();
                phase = (phase + pitch / SAMPLE_RATE as f32).fract();
                (1..=40)
                    .map(|harmonic| {
                        let frequency = pitch * harmonic as f32;
                        let weight: f32 = formants
                            .iter()
                            .map(|(center, width)| {
                                (-((frequency - center) / width).powi(2) / 2.0).exp()
                            })
                            .sum::<f32>()
                            + 0.05;
                        weight / harmonic as f32 * (TAU * phase * harmonic as f32).sin()
                    })
                    .sum::<f32>()
            };
            *sample = 0.12 * envelope * value;
        }
        at = end + pause;
    }
    samples
}

fn percentile(values: &[f64], fraction: f64) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[((sorted.len() - 1) as f64 * fraction).round() as usize]
}

fn summary_microseconds(values: &[f64]) -> Value {
    json!({
        "mean_us": values.iter().sum::<f64>() / values.len().max(1) as f64,
        "p50_us": percentile(values, 0.5),
        "p95_us": percentile(values, 0.95),
        "p99_us": percentile(values, 0.99),
    })
}

/// The Opus mode a packet's TOC byte names (RFC 6716 §3.1).
fn packet_mode(packet: &[u8]) -> &'static str {
    match packet.first().map(|toc| toc >> 3) {
        Some(0..=11) => "silk",
        Some(12..=15) => "hybrid",
        Some(_) => "celt",
        None => "empty",
    }
}

fn run() -> BenchResult<Value> {
    let signal = speech_like_signal();
    let mut codec_runs = Vec::new();
    for complexity in [None, Some(9), Some(10)] {
        for packet_milliseconds in [10, 20] {
            for is_fec_on in [true, false] {
                codec_runs.push(codec_run(
                    &signal,
                    complexity,
                    packet_milliseconds,
                    is_fec_on,
                )?);
            }
        }
    }
    let mut report = json!({
        "signal": format!("speech-like, {SECONDS} s, 48 kHz mono, seeded"),
        "bitrate": BITS_PER_SECOND,
        "codec": codec_runs,
    });
    lab_measures(&signal, &mut report)?;
    Ok(report)
}

/// The desktop's encoder (`codec.rs`: voice application, FEC planned for 10 % loss, no DTX, 64 kbit/s) with
/// one setting changed, and a decoder fed its packets, losses concealed or recovered by FEC.
fn codec_run(
    signal: &[f32],
    complexity: Option<i32>,
    packet_milliseconds: usize,
    is_fec_on: bool,
) -> BenchResult<Value> {
    let mut encoder = opus::Encoder::new(48_000, opus::Channels::Mono, opus::Application::Voip)?;
    encoder.set_inband_fec(is_fec_on)?;
    encoder.set_packet_loss_perc(EXPECTED_PACKET_LOSS_PERCENT)?;
    encoder.set_dtx(false)?;
    encoder.set_bitrate(opus::Bitrate::Bits(BITS_PER_SECOND))?;
    if let Some(complexity) = complexity {
        encoder.set_complexity(complexity)?;
    }
    let effective_complexity = encoder.get_complexity()?;
    let lookahead_samples = encoder.get_lookahead()?;
    let packet_samples = SAMPLE_RATE * packet_milliseconds / 1_000;
    let mut packet = vec![0_u8; 1_275];
    let mut packets = Vec::new();
    let mut encode_times = Vec::new();
    for chunk in signal.chunks_exact(packet_samples) {
        let started = Instant::now();
        let length = encoder.encode_float(chunk, &mut packet)?;
        encode_times.push(started.elapsed().as_secs_f64() * 1e6);
        packets.push(packet[..length].to_vec());
    }
    let mut decoder = opus::Decoder::new(48_000, opus::Channels::Mono)?;
    let mut output = vec![0.0_f32; 5_760];
    let (mut decode_times, mut conceal_times, mut fec_times) = (Vec::new(), Vec::new(), Vec::new());
    for (index, packet) in packets.iter().enumerate() {
        // Every tenth packet is "lost": recovered from the next one's FEC, or concealed.
        if index % 10 == 5 {
            let started = Instant::now();
            decoder.decode_float(&[], &mut output[..packet_samples], false)?;
            conceal_times.push(started.elapsed().as_secs_f64() * 1e6);
            if let Some(next) = packets.get(index + 1) {
                let started = Instant::now();
                decoder.decode_float(next, &mut output[..packet_samples], true)?;
                fec_times.push(started.elapsed().as_secs_f64() * 1e6);
            }
            continue;
        }
        let started = Instant::now();
        decoder.decode_float(packet, &mut output, false)?;
        decode_times.push(started.elapsed().as_secs_f64() * 1e6);
    }
    let mut modes = std::collections::BTreeMap::new();
    for packet in &packets {
        *modes.entry(packet_mode(packet)).or_insert(0_usize) += 1;
    }
    let bytes: usize = packets.iter().map(Vec::len).sum();
    let per_10_ms = |values: &[f64]| -> f64 {
        values.iter().sum::<f64>() / values.len().max(1) as f64 * 10.0 / packet_milliseconds as f64
    };
    Ok(json!({
        "complexity": effective_complexity,
        "complexity_set": complexity,
        "packet_ms": packet_milliseconds,
        "fec": is_fec_on,
        "lookahead_ms": f64::from(lookahead_samples) / 48.0,
        "packets_per_second": 1_000 / packet_milliseconds,
        "payload_kbps": bytes as f64 * 8.0 / SECONDS as f64 / 1_000.0,
        "modes": modes,
        "encode": summary_microseconds(&encode_times),
        "encode_us_per_10ms": per_10_ms(&encode_times),
        "decode": summary_microseconds(&decode_times),
        "decode_us_per_10ms": per_10_ms(&decode_times),
        "conceal": summary_microseconds(&conceal_times),
        "fec_recover": summary_microseconds(&fec_times),
    }))
}

#[cfg(not(feature = "voice-lab"))]
#[allow(
    clippy::unnecessary_wraps,
    reason = "the voice-lab build can fail here"
)]
fn lab_measures(_signal: &[f32], report: &mut Value) -> BenchResult<()> {
    report["lab"] = json!("build with --features voice-lab for the chain and loss measures");
    Ok(())
}

#[cfg(feature = "voice-lab")]
fn lab_measures(signal: &[f32], report: &mut Value) -> BenchResult<()> {
    report["lab"] = json!({ "chain": chain_measures(signal)?, "loss": loss_measures(signal)? });
    Ok(())
}

#[cfg(feature = "voice-lab")]
fn microseconds(nanoseconds: &[u64]) -> Vec<f64> {
    nanoseconds
        .iter()
        .map(|value| *value as f64 / 1_000.0)
        .collect()
}

/// The processing chain per 10 ms frame, whole and without each of its heavy stages.
#[cfg(feature = "voice-lab")]
fn chain_measures(signal: &[f32]) -> BenchResult<Vec<Value>> {
    use mellow_media::InputMode;
    use mellow_media::lab::{ChainVariant, Denoiser, GateVariant, PipelineVariant, run_pipeline};

    // The far end: the same kind of signal, shifted, as the speakers' sound the canceller sees.
    let far_end: Vec<f32> = signal
        .iter()
        .cycle()
        .skip(SAMPLE_RATE * 7)
        .take(signal.len())
        .map(|sample| sample * 0.5)
        .collect();
    let product = ChainVariant::product();
    let chains = [
        ("product (echo canceller, RNNoise, AGC2 after)", product),
        (
            "product without RNNoise",
            ChainVariant {
                denoiser: Denoiser::Off,
                ..product
            },
        ),
        (
            "product without echo canceller",
            ChainVariant {
                is_echo_cancellation_on: false,
                ..product
            },
        ),
        (
            "product without automatic gain",
            ChainVariant {
                gain_control: None,
                ..product
            },
        ),
    ];
    let mut runs = Vec::new();
    for (name, chain) in chains {
        let variant = PipelineVariant {
            chain,
            gate: GateVariant::Product(InputMode::default()),
            codec: None,
        };
        let output = run_pipeline(&variant, signal, Some(&far_end), 40)?;
        runs.push(json!({
            "chain": name,
            "per_10ms": summary_microseconds(&microseconds(&output.processing_nanoseconds)),
        }));
    }
    Ok(runs)
}

/// The desktop's chain, encoder and receive side over a network losing 0 to 20 % with jitter.
#[cfg(feature = "voice-lab")]
fn loss_measures(signal: &[f32]) -> BenchResult<Vec<Value>> {
    use mellow_media::InputMode;
    use mellow_media::lab::{
        ChainVariant, CodecPath, GateVariant, LossModel, NetworkVariant, OpusApplication,
        OpusBandwidth, OpusVariant, PipelineVariant, run_pipeline,
    };

    // ADR-0066's encoder (`codec.rs`), not `OpusVariant::product`, which still describes 32 kbit/s
    // with DTX.
    let desktop_opus = OpusVariant {
        bits_per_second: BITS_PER_SECOND,
        complexity: None,
        application: OpusApplication::Voip,
        bandwidth: OpusBandwidth::Auto,
        is_fec_on: true,
        expected_loss_percent: EXPECTED_PACKET_LOSS_PERCENT,
        is_dtx_on: false,
        dred_duration_frames: 0,
    };
    let mut runs = Vec::new();
    for loss_fraction in [0.0, 0.05, 0.10, 0.20] {
        for jitter_milliseconds in [0.0, 20.0, 60.0] {
            let variant = PipelineVariant {
                chain: ChainVariant::product(),
                gate: GateVariant::Product(InputMode::default()),
                codec: Some(CodecPath {
                    opus: desktop_opus,
                    decoder_complexity: 0,
                    is_dred_on: false,
                    network: NetworkVariant {
                        loss: if loss_fraction > 0.0 {
                            LossModel::Random { loss_fraction }
                        } else {
                            LossModel::None
                        },
                        jitter_milliseconds,
                        ..NetworkVariant::perfect()
                    },
                }),
            };
            let output = run_pipeline(&variant, signal, None, 40)?;
            runs.push(json!({
                "loss": loss_fraction,
                "jitter_ms": jitter_milliseconds,
                "base_delay_ms": NetworkVariant::perfect().base_delay_milliseconds,
                "packets_lost": output.packets_lost,
                "packets_sent": output.packets_sent,
                "send_to_play_latency_ms": latency_milliseconds(&output.processed, &output.received),
                "receive_per_10ms": summary_microseconds(&microseconds(&output.receiving_nanoseconds)),
                "encode_per_20ms": summary_microseconds(&microseconds(&output.encoding_nanoseconds)),
            }));
        }
    }
    Ok(runs)
}

/// The delay between what was encoded and what is played, by the peak of the cross-correlation
/// of their 1 ms envelopes after the first 20 s, once the jitter buffer has settled (0 to 400 ms
/// searched).
#[cfg(feature = "voice-lab")]
fn latency_milliseconds(sent: &[f32], played: &[f32]) -> f64 {
    let envelope = |samples: &[f32]| -> Vec<f32> {
        samples
            .chunks(48)
            .skip(20_000)
            .map(|chunk| chunk.iter().map(|sample| sample.abs()).sum::<f32>())
            .collect()
    };
    let (sent, played) = (envelope(sent), envelope(played));
    (0..400_usize)
        .max_by(|a, b| {
            let score = |lag: usize| -> f32 {
                sent.iter()
                    .zip(played.iter().skip(lag))
                    .map(|(a, b)| a * b)
                    .sum()
            };
            score(*a).total_cmp(&score(*b))
        })
        .unwrap_or(0) as f64
}
