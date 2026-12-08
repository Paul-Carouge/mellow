//! The offline voice bench's runner (`docs/voice-quality-bench.md`): reads a job file written by
//! `tools/voice-bench/bench.py`, runs each job through `mellow_media::lab` (the desktop's own
//! voice chain and its variants) and writes the audio and a results file.
//!
//! ```text
//! cargo run -p mellow-media --release --features voice-lab --example voice_bench -- jobs.json results.json
//! ```
//!
//! Audio files are raw little-endian `f32`, mono; the Python side converts.

// A command-line tool: it reports progress and errors on the terminal.
#![allow(clippy::print_stdout, clippy::print_stderr)]
// Settings read from JSON as `f64` are small decimals (dB, milliseconds, gains) kept as `f32`.
#![allow(clippy::cast_possible_truncation)]

use std::error::Error;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use mellow_media::lab::{
    ChainVariant, CodecPath, DeEsser, Denoiser, GainControl, GainShaping, GateVariant,
    LabInterpolation, LimiterVariant, LossModel, NetworkVariant, OpusApplication, OpusBandwidth,
    OpusVariant, PipelineVariant, PostStages, SpectralShaping, WebRtcLevel, mix_voices,
    opus_defaults, resample, run_pipeline,
};
use mellow_media::{EqualizerDecibels, InputMode, Sensitivity};
use serde_json::{Value, json};

type BenchResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

fn main() -> std::process::ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [jobs_path, results_path] = arguments.as_slice() else {
        eprintln!("usage: voice_bench <jobs.json> <results.json>");
        return std::process::ExitCode::FAILURE;
    };
    match run(Path::new(jobs_path), Path::new(results_path)) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("voice_bench: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run(jobs_path: &Path, results_path: &Path) -> BenchResult<()> {
    let file: Value = serde_json::from_slice(&std::fs::read(jobs_path)?)?;
    let jobs = file["jobs"].as_array().ok_or("no `jobs` array")?;
    let threads = file["threads"]
        .as_u64()
        .and_then(|threads| usize::try_from(threads).ok())
        .unwrap_or(1)
        .max(1);
    let next = AtomicUsize::new(0);
    let results = Mutex::new(vec![Value::Null; jobs.len()]);
    let failures = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(index) else {
                        break;
                    };
                    match run_job(job) {
                        Ok(result) => {
                            if let Ok(mut results) = results.lock() {
                                results[index] = result;
                            }
                        }
                        Err(error) => {
                            if let Ok(mut failures) = failures.lock() {
                                failures.push(format!("job {}: {error}", job["id"]));
                            }
                        }
                    }
                    let done = index + 1;
                    if done.is_multiple_of(25) || done == jobs.len() {
                        eprintln!("{done}/{} jobs", jobs.len());
                    }
                }
            });
        }
    });
    let failures = failures.into_inner().map_err(|_| "a job thread panicked")?;
    if !failures.is_empty() {
        return Err(failures.join("\n").into());
    }
    let results = results.into_inner().map_err(|_| "a job thread panicked")?;
    std::fs::write(results_path, serde_json::to_vec_pretty(&results)?)?;
    Ok(())
}

fn run_job(job: &Value) -> BenchResult<Value> {
    match job["kind"].as_str() {
        Some("pipeline") => run_pipeline_job(job),
        Some("mix") => run_mix_job(job),
        Some("resample") => run_resample_job(job),
        Some("info") => {
            let (complexity, lookahead, version) = opus_defaults()?;
            Ok(json!({ "id": job["id"], "opus_version": version,
                "opus_default_complexity": complexity, "opus_lookahead_samples": lookahead }))
        }
        other => Err(format!("unknown job kind {other:?}").into()),
    }
}

fn run_pipeline_job(job: &Value) -> BenchResult<Value> {
    let variant = parse_pipeline(&job["variant"])?;
    let microphone = read_samples(path_of(job, "microphone")?)?;
    let far_end = match job["far_end"].as_str() {
        Some(path) => Some(read_samples(Path::new(path))?),
        None => None,
    };
    let delay = job["playback_delay_ms"]
        .as_i64()
        .and_then(|delay| i32::try_from(delay).ok())
        .unwrap_or(40);
    let output = run_pipeline(&variant, &microphone, far_end.as_deref(), delay)?;
    if let Some(path) = job["output_processed"].as_str() {
        write_samples(Path::new(path), &output.processed)?;
    }
    if let Some(path) = job["output_received"].as_str() {
        write_samples(Path::new(path), &output.received)?;
    }
    let decisions = output.decisions.map(|counts| {
        json!({ "decoded": counts.decoded, "fec": counts.recovered_by_fec,
            "dred": counts.recovered_by_dred, "concealed": counts.concealed,
            "silence": counts.silence })
    });
    Ok(json!({
        "id": job["id"],
        "processing_ns": timing(&output.processing_nanoseconds),
        "encoding_ns": timing(&output.encoding_nanoseconds),
        "receiving_ns": timing(&output.receiving_nanoseconds),
        "packets_encoded": output.packets_encoded,
        "packets_sent": output.packets_sent,
        "packets_lost": output.packets_lost,
        "payload_bytes": output.payload_bytes,
        "decisions": decisions,
    }))
}

fn run_mix_job(job: &Value) -> BenchResult<Value> {
    let voices = job["voices"]
        .as_array()
        .ok_or("no voices")?
        .iter()
        .map(|path| read_samples(Path::new(path.as_str().ok_or("bad voice path")?)))
        .collect::<BenchResult<Vec<_>>>()?;
    let gains = job["gains"]
        .as_array()
        .ok_or("no gains")?
        .iter()
        .map(|gain| number(gain).map(|gain| gain as f32))
        .collect::<BenchResult<Vec<f32>>>()?;
    let limiter = match job["limiter"]["kind"].as_str() {
        Some("clip") => LimiterVariant::Clip,
        Some("product") => LimiterVariant::Product,
        Some("lookahead") => LimiterVariant::Lookahead {
            lookahead_milliseconds: number(&job["limiter"]["lookahead_ms"])? as f32,
            release_milliseconds: number(&job["limiter"]["release_ms"])? as f32,
            ceiling_decibels: number(&job["limiter"]["ceiling_db"])? as f32,
        },
        other => return Err(format!("unknown limiter {other:?}").into()),
    };
    let output = mix_voices(&voices, &gains, limiter);
    write_samples(path_of(job, "output")?, &output.mixed)?;
    Ok(
        json!({ "id": job["id"], "overs_before_limiter": output.samples_over_full_scale_before_limiter,
        "mixing_ns": timing(&output.nanoseconds_per_frame) }),
    )
}

fn run_resample_job(job: &Value) -> BenchResult<Value> {
    let input = read_samples(path_of(job, "input")?)?;
    let rate = |key: &str| -> BenchResult<u32> {
        Ok(u32::try_from(
            job[key].as_u64().ok_or(format!("no {key}"))?,
        )?)
    };
    let interpolation = match job["interpolation"].as_str() {
        Some("cubic") => LabInterpolation::Cubic,
        _ => LabInterpolation::Sinc,
    };
    let chunk = usize::try_from(job["chunk"].as_u64().ok_or("no chunk")?)?;
    let ratio = job["ratio"].as_f64().unwrap_or(1.0);
    let start = std::time::Instant::now();
    let output = resample(
        &input,
        rate("input_rate")?,
        rate("output_rate")?,
        interpolation,
        chunk,
        ratio,
    )?;
    let elapsed = start.elapsed().as_secs_f64();
    write_samples(path_of(job, "output")?, &output)?;
    #[allow(clippy::cast_precision_loss)] // sample counts are small
    let seconds = input.len() as f64 / f64::from(rate("input_rate")?);
    Ok(json!({ "id": job["id"], "output_samples": output.len(),
        "microseconds_per_10_ms": elapsed / seconds * 0.01 * 1e6 }))
}

/// Median, 99th percentile, mean and maximum, in nanoseconds.
fn timing(nanoseconds: &[u64]) -> Value {
    if nanoseconds.is_empty() {
        return Value::Null;
    }
    let mut sorted = nanoseconds.to_vec();
    sorted.sort_unstable();
    let at = |fraction: f64| {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        let index = ((sorted.len() - 1) as f64 * fraction).round() as usize;
        sorted[index]
    };
    #[allow(clippy::cast_precision_loss)]
    let mean = sorted.iter().sum::<u64>() as f64 / sorted.len() as f64;
    json!({ "median": at(0.5), "p99": at(0.99), "mean": mean, "max": sorted[sorted.len() - 1],
        "count": sorted.len() })
}

fn number(value: &Value) -> BenchResult<f64> {
    value
        .as_f64()
        .ok_or_else(|| format!("not a number: {value}").into())
}

fn path_of<'job>(job: &'job Value, key: &str) -> BenchResult<&'job Path> {
    job[key]
        .as_str()
        .map(Path::new)
        .ok_or_else(|| format!("no `{key}` path").into())
}

fn read_samples(path: &Path) -> BenchResult<Vec<f32>> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect())
}

fn write_samples(path: &Path, samples: &[f32]) -> BenchResult<()> {
    let bytes: Vec<u8> = samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect();
    std::fs::write(path, bytes).map_err(|error| format!("{}: {error}", path.display()).into())
}

// ---------------------------------------------------------------------------------------------
// Variants from JSON; a missing field keeps the desktop's value.
// ---------------------------------------------------------------------------------------------

fn parse_pipeline(value: &Value) -> BenchResult<PipelineVariant> {
    Ok(PipelineVariant {
        chain: parse_chain(&value["chain"])?,
        gate: parse_gate(&value["gate"])?,
        codec: if value["codec"].is_null() {
            None
        } else {
            Some(parse_codec(&value["codec"])?)
        },
    })
}

fn parse_chain(value: &Value) -> BenchResult<ChainVariant> {
    let product = ChainVariant::product();
    let denoiser = match value["denoiser"].as_str() {
        None => product.denoiser,
        Some("off") => Denoiser::Off,
        Some("rnnoise") => Denoiser::RnNoise,
        Some("webrtc-low") => Denoiser::WebRtc(WebRtcLevel::Low),
        Some("webrtc-moderate") => Denoiser::WebRtc(WebRtcLevel::Moderate),
        Some("webrtc-high") => Denoiser::WebRtc(WebRtcLevel::High),
        Some("webrtc-veryhigh") => Denoiser::WebRtc(WebRtcLevel::VeryHigh),
        Some(other) => return Err(format!("unknown denoiser {other}").into()),
    };
    let gain_control = match &value["agc"] {
        Value::Null => product.gain_control,
        Value::Bool(false) => None,
        Value::String(name) if name == "product" => Some(GainControl::product()),
        Value::Object(_) => {
            let defaults = GainControl::product();
            let field = |key: &str, default: f32| {
                value["agc"][key]
                    .as_f64()
                    .map_or(default, |number| number as f32)
            };
            Some(GainControl {
                headroom_decibels: field("headroom_db", defaults.headroom_decibels),
                maximum_gain_decibels: field("max_gain_db", defaults.maximum_gain_decibels),
                initial_gain_decibels: field("initial_gain_db", defaults.initial_gain_decibels),
                maximum_gain_change_decibels_per_second: field(
                    "max_change_db_per_s",
                    defaults.maximum_gain_change_decibels_per_second,
                ),
                maximum_output_noise_level_dbfs: field(
                    "max_noise_dbfs",
                    defaults.maximum_output_noise_level_dbfs,
                ),
            })
        }
        other => return Err(format!("bad agc {other}").into()),
    };
    let voice_enhancement = match &value["enhancement"] {
        Value::Array(bands) if bands.len() == 3 => Some(EqualizerDecibels::new(
            number(&bands[0])? as f32,
            number(&bands[1])? as f32,
            number(&bands[2])? as f32,
        )),
        _ => product.voice_enhancement,
    };
    Ok(ChainVariant {
        is_echo_cancellation_on: value["aec"]
            .as_bool()
            .unwrap_or(product.is_echo_cancellation_on),
        denoiser,
        gain_control,
        is_gain_after_denoiser: value["agc_after_denoiser"].as_bool().unwrap_or(false),
        voice_enhancement,
        input_volume: value["input_volume"]
            .as_f64()
            .map_or(product.input_volume, |volume| volume as f32),
        denoiser_shaping: parse_shaping(&value["shaping"])?,
        post: parse_post(&value["post"])?,
        is_processing_at_48_kilohertz: value["rate_48k"].as_bool().unwrap_or(false),
    })
}

/// `{"dry": 0.3}` or `{"floor_db": -15, "attack_ms": 0, "release_ms": 80, "lookahead": 2}`.
fn parse_shaping(value: &Value) -> BenchResult<Option<GainShaping>> {
    if value.is_null() {
        return Ok(None);
    }
    if let Some(dry) = value["dry"].as_f64() {
        return Ok(Some(GainShaping::DryMix {
            dry_gain: dry as f32,
        }));
    }
    let field = |key: &str, default: f64| value[key].as_f64().unwrap_or(default) as f32;
    Ok(Some(GainShaping::Spectral(SpectralShaping {
        floor_decibels: field("floor_db", -100.0),
        attack_milliseconds: field("attack_ms", 0.0),
        release_milliseconds: field("release_ms", 0.0),
        lookahead_frames: usize::try_from(value["lookahead"].as_u64().unwrap_or(0))?,
    })))
}

/// `{"high_pass_hz": 90, "de_esser": [-6, 6], "fixed_gain_db": 6}`, every field optional.
fn parse_post(value: &Value) -> BenchResult<PostStages> {
    let de_esser = match &value["de_esser"] {
        Value::Array(pair) if pair.len() == 2 => Some(DeEsser {
            threshold_decibels: number(&pair[0])? as f32,
            maximum_reduction_decibels: number(&pair[1])? as f32,
        }),
        _ => None,
    };
    Ok(PostStages {
        high_pass_hertz: value["high_pass_hz"].as_f64().map(|hertz| hertz as f32),
        de_esser,
        fixed_gain_decibels: value["fixed_gain_db"].as_f64().map(|gain| gain as f32),
    })
}

fn parse_gate(value: &Value) -> BenchResult<GateVariant> {
    let milliseconds = |key: &str, default: u32| {
        value[key]
            .as_u64()
            .and_then(|number| u32::try_from(number).ok())
            .unwrap_or(default)
    };
    Ok(match value["mode"].as_str() {
        None | Some("automatic") => {
            GateVariant::Product(InputMode::VoiceActivity(Sensitivity::Automatic))
        }
        Some("threshold") => GateVariant::Product(InputMode::VoiceActivity(
            Sensitivity::ThresholdDecibels(number(&value["threshold_db"])? as f32),
        )),
        Some("smooth") => GateVariant::Smooth {
            threshold_decibels: number(&value["threshold_db"])? as f32,
            hold_milliseconds: milliseconds("hold_ms", 250),
            fade_in_milliseconds: milliseconds("fade_in_ms", 5),
            fade_out_milliseconds: milliseconds("fade_out_ms", 50),
            lookahead_frames: usize::try_from(milliseconds("lookahead_frames", 0))?,
        },
        Some(other) => return Err(format!("unknown gate {other}").into()),
    })
}

fn parse_codec(value: &Value) -> BenchResult<CodecPath> {
    let product = OpusVariant::product();
    let int = |key: &str, default: i32| -> BenchResult<i32> {
        Ok(match value[key].as_i64() {
            Some(number) => i32::try_from(number)?,
            None => default,
        })
    };
    let opus = OpusVariant {
        bits_per_second: int("bitrate", product.bits_per_second)?,
        complexity: value["complexity"]
            .as_i64()
            .map(i32::try_from)
            .transpose()?,
        application: match value["application"].as_str() {
            None | Some("voip") => OpusApplication::Voip,
            Some("audio") => OpusApplication::Audio,
            Some(other) => return Err(format!("unknown application {other}").into()),
        },
        bandwidth: match value["bandwidth"].as_str() {
            None | Some("auto") => OpusBandwidth::Auto,
            Some("wideband") => OpusBandwidth::Wideband,
            Some("superwideband") => OpusBandwidth::SuperWideband,
            Some("fullband") => OpusBandwidth::Fullband,
            Some(other) => return Err(format!("unknown bandwidth {other}").into()),
        },
        is_fec_on: value["fec"].as_bool().unwrap_or(product.is_fec_on),
        expected_loss_percent: int("loss_percent", product.expected_loss_percent)?,
        is_dtx_on: value["dtx"].as_bool().unwrap_or(product.is_dtx_on),
        dred_duration_frames: int("dred_frames", 0)?,
    };
    let network = &value["network"];
    let perfect = NetworkVariant::perfect();
    let fraction = network["loss_fraction"].as_f64().unwrap_or(0.0);
    Ok(CodecPath {
        opus,
        decoder_complexity: int("decoder_complexity", 0)?,
        is_dred_on: value["dred"].as_bool().unwrap_or(false),
        network: NetworkVariant {
            loss: match network["loss"].as_str() {
                None | Some("none") => LossModel::None,
                Some("random") => LossModel::Random {
                    loss_fraction: fraction,
                },
                Some("bursts") => LossModel::Bursts {
                    loss_fraction: fraction,
                    mean_burst_packets: network["mean_burst"].as_f64().unwrap_or(3.0),
                },
                Some(other) => return Err(format!("unknown loss model {other}").into()),
            },
            jitter_milliseconds: network["jitter_ms"]
                .as_f64()
                .unwrap_or(perfect.jitter_milliseconds),
            base_delay_milliseconds: network["base_delay_ms"]
                .as_f64()
                .unwrap_or(perfect.base_delay_milliseconds),
            sender_clock_ppm: network["sender_ppm"]
                .as_f64()
                .unwrap_or(perfect.sender_clock_ppm),
            seed: network["seed"].as_u64().unwrap_or(perfect.seed),
        },
    })
}
