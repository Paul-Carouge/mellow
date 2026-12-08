//! The offline voice bench (`examples/voice_bench.rs`, `docs/voice-quality-bench.md`): whole
//! recordings go through the desktop's own voice chain, frame by frame as the audio engine runs
//! it (processing, gate, Opus, a simulated network, the jitter buffer, the decoder, mixing,
//! resampling), and through variants of it, with each stage timed. The desktop never enables the
//! `voice-lab` feature.
//!
//! Wherever a variant equals what the desktop does, the desktop's own type runs (`VoiceProcessor`,
//! `InputGate`, `VoiceEncoder`, `ReceiveSlot`, `PeakLimiter`, `StreamResampler`); the variants
//! re-assemble the same building blocks (`sonora`, `nnnoiseless`, libopus) with other settings,
//! and tests check that each re-assembly, set like the desktop, gives the desktop's exact output.

use std::collections::{BTreeMap, VecDeque};
use std::ffi::c_int;
use std::sync::Arc;
use std::time::Instant;

use nnnoiseless::DenoiseState;
use opusic_sys as ffi;
use sonora::config::{
    AdaptiveDigital, EchoCanceller, GainController2, HighPassFilter, NoiseSuppression,
    NoiseSuppressionLevel,
};
use sonora::{AudioProcessing, Config, StreamConfig};
use str0m::media::Mid;

use crate::audio_engine::ReceiveSlot;
use crate::audio_format::{
    Frame, MAXIMUM_SAMPLES_PER_OPUS_PACKET, SAMPLES_PER_FRAME, SAMPLES_PER_PACKET,
    VOICE_SAMPLE_RATE,
};
use crate::codec::{VoiceEncoder, packet_duration_samples};
use crate::enhancement::{EqualizerDecibels, PeakLimiter, VoiceEnhancer};
use crate::input_gate::{InputGate, InputMode};
use crate::jitter_buffer::{DriftSteering, JitterBuffer, MAXIMUM_STEERING_RATIO, PlayoutDecision};
use crate::level::{decibels_full_scale, root_mean_square};
use crate::mixer::{clamped_volume, mix_into};
use crate::offer::ReceiveSlotKind;
use crate::processing::{NoiseSuppressionMode, ProcessingSettings, VoiceProcessor};
use crate::resampling::{Interpolation, StreamResampler};

/// One 10 ms frame at 48 kHz, the unit of every stage.
pub const FRAME_SAMPLES: usize = SAMPLES_PER_FRAME;

/// `RNNoise` works on 16-bit sample values held in `f32` (as in `processing.rs`).
const RNNOISE_SCALE: f32 = 32_768.0;
/// The RTP time of the first packet: far from zero, as real streams are.
const FIRST_RTP_TIMESTAMP: u64 = 1_000_000;
/// Frames rendered after the last input frame, so the receive side drains its buffer.
const DRAIN_FRAMES: usize = 60;
/// The longest DRED history asked of a packet: one second.
const MAXIMUM_DRED_SAMPLES: i32 = 48_000;

/// Something in the bench failed: a codec, a resampler or a bad variant.
#[derive(Debug, thiserror::Error)]
#[error("voice lab: {0}")]
pub struct LabError(String);

impl LabError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

// ---------------------------------------------------------------------------------------------
// Capture chain
// ---------------------------------------------------------------------------------------------

/// WebRTC's noise suppression strength (`sonora`); the desktop's "Standard" is `Moderate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebRtcLevel {
    Low,
    Moderate,
    High,
    VeryHigh,
}

/// Which noise suppressor runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denoiser {
    Off,
    WebRtc(WebRtcLevel),
    /// `nnnoiseless`, the desktop's "Advanced" (default).
    RnNoise,
}

/// AGC2's adaptive digital controller (`sonora`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GainControl {
    pub headroom_decibels: f32,
    pub maximum_gain_decibels: f32,
    pub initial_gain_decibels: f32,
    pub maximum_gain_change_decibels_per_second: f32,
    pub maximum_output_noise_level_dbfs: f32,
}

impl GainControl {
    /// `AdaptiveDigital::default()`, what the desktop runs.
    #[must_use]
    pub fn product() -> Self {
        let defaults = AdaptiveDigital::default();
        Self {
            headroom_decibels: defaults.headroom_db,
            maximum_gain_decibels: defaults.max_gain_db,
            initial_gain_decibels: defaults.initial_gain_db,
            maximum_gain_change_decibels_per_second: defaults.max_gain_change_db_per_second,
            maximum_output_noise_level_dbfs: defaults.max_output_noise_level_dbfs,
        }
    }

    fn adaptive_digital(self) -> AdaptiveDigital {
        AdaptiveDigital {
            headroom_db: self.headroom_decibels,
            max_gain_db: self.maximum_gain_decibels,
            initial_gain_db: self.initial_gain_decibels,
            max_gain_change_db_per_second: self.maximum_gain_change_decibels_per_second,
            max_output_noise_level_dbfs: self.maximum_output_noise_level_dbfs,
        }
    }
}

/// One microphone processing chain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChainVariant {
    pub is_echo_cancellation_on: bool,
    pub denoiser: Denoiser,
    pub gain_control: Option<GainControl>,
    /// Automatic gain after `RNNoise`, as the desktop runs it; otherwise inside WebRTC's
    /// processing, before it (the desktop until the bench measured it).
    pub is_gain_after_denoiser: bool,
    pub voice_enhancement: Option<EqualizerDecibels>,
    pub input_volume: f32,
    /// What is done to `RNNoise`'s output (bench prototypes); `None` keeps it as it is.
    pub denoiser_shaping: Option<GainShaping>,
    /// Stages after the gain (bench prototypes).
    pub post: PostStages,
    /// WebRTC's processing at 48 kHz inside; `sonora`'s default (the desktop's) is 32 kHz, which
    /// drops everything above 16 kHz.
    pub is_processing_at_48_kilohertz: bool,
}

/// Limits on what `RNNoise` takes away.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GainShaping {
    /// `(1 - dry) x RNNoise + dry x the input` (delay-aligned): noise is lowered by at most
    /// `-20 log10(dry)` dB, and the voice keeps its level.
    DryMix { dry_gain: f32 },
    /// `RNNoise`'s gain per FFT bin (its output against its input, 20 ms frames), applied to the
    /// input with a floor, a fast attack and slow release, and optionally the largest gain of the
    /// next frames (look-ahead) so word starts are not cut.
    Spectral(SpectralShaping),
}

/// Settings of [`GainShaping::Spectral`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpectralShaping {
    pub floor_decibels: f32,
    pub attack_milliseconds: f32,
    pub release_milliseconds: f32,
    pub lookahead_frames: usize,
}

/// Prototype stages after the automatic gain.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PostStages {
    /// A second-order Butterworth high-pass (no resonance bump).
    pub high_pass_hertz: Option<f32>,
    pub de_esser: Option<DeEsser>,
    /// A fixed gain followed by a look-ahead limiter.
    pub fixed_gain_decibels: Option<f32>,
}

/// A dynamic cut of the 5 to 9 kHz band when it dominates the voice (sibilants).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeEsser {
    /// The band's level against the whole signal's above which it is reduced.
    pub threshold_decibels: f32,
    pub maximum_reduction_decibels: f32,
}

impl ChainVariant {
    /// The desktop's default settings.
    #[must_use]
    pub fn product() -> Self {
        let settings = ProcessingSettings::default();
        Self {
            is_echo_cancellation_on: settings.is_echo_cancellation_on,
            denoiser: match settings.noise_suppression {
                NoiseSuppressionMode::Off => Denoiser::Off,
                NoiseSuppressionMode::Standard => Denoiser::WebRtc(WebRtcLevel::Moderate),
                NoiseSuppressionMode::Advanced => Denoiser::RnNoise,
            },
            gain_control: settings.is_automatic_gain_on.then(GainControl::product),
            is_gain_after_denoiser: settings.noise_suppression == NoiseSuppressionMode::Advanced,
            voice_enhancement: settings.voice_enhancement,
            input_volume: settings.input_volume,
            denoiser_shaping: None,
            post: PostStages::default(),
            is_processing_at_48_kilohertz: false,
        }
    }

    /// The desktop's settings for this variant, when the desktop can be set that way.
    fn as_product_settings(&self) -> Option<ProcessingSettings> {
        if self.denoiser_shaping.is_some()
            || self.post != PostStages::default()
            || self.is_processing_at_48_kilohertz
        {
            return None;
        }
        let noise_suppression = match self.denoiser {
            Denoiser::Off => NoiseSuppressionMode::Off,
            Denoiser::WebRtc(WebRtcLevel::Moderate) => NoiseSuppressionMode::Standard,
            Denoiser::RnNoise => NoiseSuppressionMode::Advanced,
            Denoiser::WebRtc(_) => return None,
        };
        let is_gain_as_the_desktop_has_it = match self.gain_control {
            None => true,
            // The desktop runs the gain after RNNoise (`processing.rs`), ahead of WebRTC's.
            Some(gain) => {
                // Without RNNoise the flag changes nothing (`LabProcessor::new`).
                gain == GainControl::product()
                    && (self.is_gain_after_denoiser || self.denoiser != Denoiser::RnNoise)
            }
        };
        is_gain_as_the_desktop_has_it.then_some(ProcessingSettings {
            is_echo_cancellation_on: self.is_echo_cancellation_on,
            noise_suppression,
            is_automatic_gain_on: self.gain_control.is_some(),
            voice_enhancement: self.voice_enhancement,
            input_volume: self.input_volume,
        })
    }
}

/// The chain the variants re-assemble, in `processing.rs`'s order unless the gain moves.
struct LabProcessor {
    variant: ChainVariant,
    front: AudioProcessing,
    rnnoise: Option<Box<DenoiseState<'static>>>,
    /// AGC2 alone, after `RNNoise`.
    back: Option<AudioProcessing>,
    enhancer: Option<VoiceEnhancer>,
    scratch: Frame,
    /// The previous frame's input to `RNNoise`, which its output lines up with (10 ms later).
    previous_denoiser_input: Frame,
    shaper: Option<SpectralShaper>,
    post: PostChain,
}

fn pipeline(variant: ChainVariant) -> sonora::config::Pipeline {
    sonora::config::Pipeline {
        maximum_internal_processing_rate: if variant.is_processing_at_48_kilohertz {
            sonora::config::MaxProcessingRate::Rate48kHz
        } else {
            sonora::config::MaxProcessingRate::Rate32kHz
        },
        ..sonora::config::Pipeline::default()
    }
}

fn mono_processing(config: Config) -> AudioProcessing {
    let mono_48_kilohertz = StreamConfig::new(VOICE_SAMPLE_RATE, 1);
    AudioProcessing::builder()
        .config(config)
        .capture_config(mono_48_kilohertz)
        .render_config(mono_48_kilohertz)
        .build()
}

impl LabProcessor {
    fn new(variant: ChainVariant) -> Self {
        // The gain moves after the denoiser only when there is one to move after.
        let is_gain_late = variant.is_gain_after_denoiser && variant.denoiser == Denoiser::RnNoise;
        let gain = variant
            .gain_control
            .filter(|_| variant.voice_enhancement.is_none());
        let gain_controller = |gain: GainControl| GainController2 {
            adaptive_digital: Some(gain.adaptive_digital()),
            ..GainController2::default()
        };
        let front = mono_processing(Config {
            high_pass_filter: Some(HighPassFilter::default()),
            echo_canceller: variant.is_echo_cancellation_on.then(EchoCanceller::default),
            noise_suppression: match variant.denoiser {
                Denoiser::WebRtc(level) => Some(NoiseSuppression {
                    level: match level {
                        WebRtcLevel::Low => NoiseSuppressionLevel::Low,
                        WebRtcLevel::Moderate => NoiseSuppressionLevel::Moderate,
                        WebRtcLevel::High => NoiseSuppressionLevel::High,
                        WebRtcLevel::VeryHigh => NoiseSuppressionLevel::VeryHigh,
                    },
                    ..NoiseSuppression::default()
                }),
                Denoiser::Off | Denoiser::RnNoise => None,
            },
            gain_controller2: gain.filter(|_| !is_gain_late).map(gain_controller),
            pipeline: pipeline(variant),
            ..Config::default()
        });
        let back = gain.filter(|_| is_gain_late).map(|gain| {
            mono_processing(Config {
                gain_controller2: Some(gain_controller(gain)),
                pipeline: pipeline(variant),
                ..Config::default()
            })
        });
        Self {
            variant,
            front,
            rnnoise: (variant.denoiser == Denoiser::RnNoise).then(DenoiseState::new),
            back,
            enhancer: variant.voice_enhancement.map(VoiceEnhancer::new),
            scratch: [0.0; SAMPLES_PER_FRAME],
            previous_denoiser_input: [0.0; SAMPLES_PER_FRAME],
            shaper: match variant.denoiser_shaping {
                Some(GainShaping::Spectral(settings)) => Some(SpectralShaper::new(settings)),
                _ => None,
            },
            post: PostChain::new(variant.post),
        }
    }

    fn analyze_playback(&mut self, frame: &Frame) {
        if !self.variant.is_echo_cancellation_on {
            return;
        }
        self.scratch.copy_from_slice(frame);
        let _ = self
            .front
            .process_render_f32(&[&frame[..]], &mut [&mut self.scratch[..]]);
    }

    fn process_capture(&mut self, frame: &mut Frame, playback_delay_milliseconds: i32) {
        if self.variant.is_echo_cancellation_on {
            let _ = self.front.set_stream_delay_ms(playback_delay_milliseconds);
        }
        self.scratch.copy_from_slice(frame);
        if self
            .front
            .process_capture_f32(&[&self.scratch[..]], &mut [&mut frame[..]])
            .is_err()
        {
            frame.copy_from_slice(&self.scratch);
        }
        if let Some(rnnoise) = self.rnnoise.as_mut() {
            for (scaled, sample) in self.scratch.iter_mut().zip(frame.iter()) {
                *scaled = sample * RNNOISE_SCALE;
            }
            rnnoise.process_frame(&mut frame[..], &self.scratch);
            for sample in frame.iter_mut() {
                *sample /= RNNOISE_SCALE;
            }
            if self.variant.denoiser_shaping.is_some() {
                let mut input = [0.0; SAMPLES_PER_FRAME];
                for (unscaled, scaled) in input.iter_mut().zip(&self.scratch) {
                    *unscaled = scaled / RNNOISE_SCALE;
                }
                let aligned = std::mem::replace(&mut self.previous_denoiser_input, input);
                match (self.variant.denoiser_shaping, self.shaper.as_mut()) {
                    (_, Some(shaper)) => shaper.process(&aligned, frame),
                    (Some(GainShaping::DryMix { dry_gain }), None) => {
                        for (output, dry) in frame.iter_mut().zip(&aligned) {
                            *output = (1.0 - dry_gain) * *output + dry_gain * dry;
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(back) = self.back.as_mut() {
            self.scratch.copy_from_slice(frame);
            if back
                .process_capture_f32(&[&self.scratch[..]], &mut [&mut frame[..]])
                .is_err()
            {
                frame.copy_from_slice(&self.scratch);
            }
        }
        self.post.process(frame);
        if let Some(enhancer) = self.enhancer.as_mut() {
            enhancer.process(frame);
        }
        let input_volume = clamped_volume(self.variant.input_volume);
        if (input_volume - 1.0).abs() > f32::EPSILON {
            for sample in frame.iter_mut() {
                *sample *= input_volume;
            }
        }
    }
}

/// The 20 ms analysis frame of the spectral shaper: two 10 ms hops.
const SHAPER_FFT: usize = 2 * SAMPLES_PER_FRAME;
/// Bins averaged on each side when comparing `RNNoise`'s output to its input (50 Hz each).
const SHAPER_SMOOTHING_BINS: usize = 2;

type Spectrum = Vec<realfft::num_complex::Complex<f32>>;

/// [`GainShaping::Spectral`]: square-root Hann frames, half overlapped, so the windows sum to one.
struct SpectralShaper {
    settings: SpectralShaping,
    forward: Arc<dyn realfft::RealToComplex<f32>>,
    inverse: Arc<dyn realfft::ComplexToReal<f32>>,
    window: Vec<f32>,
    input_history: Vec<f32>,
    output_history: Vec<f32>,
    /// Input spectra and their raw gains, waiting for the look-ahead.
    pending: VecDeque<(Spectrum, Vec<f32>)>,
    gains: Vec<f32>,
    overlap: Vec<f32>,
    attack: f32,
    release: f32,
    floor: f32,
    time: Vec<f32>,
    spectrum: Spectrum,
}

/// One-pole smoothing coefficient per 10 ms step for a time constant; 0 ms jumps at once.
fn smoothing_coefficient(milliseconds: f32) -> f32 {
    if milliseconds <= 0.0 {
        1.0
    } else {
        1.0 - (-10.0 / milliseconds).exp()
    }
}

impl SpectralShaper {
    fn new(settings: SpectralShaping) -> Self {
        let mut planner = realfft::RealFftPlanner::<f32>::new();
        let forward = planner.plan_fft_forward(SHAPER_FFT);
        let inverse = planner.plan_fft_inverse(SHAPER_FFT);
        #[allow(clippy::cast_precision_loss)] // 960
        let window = (0..SHAPER_FFT)
            .map(|index| (std::f32::consts::PI * index as f32 / SHAPER_FFT as f32).sin())
            .collect();
        let bins = SHAPER_FFT / 2 + 1;
        Self {
            settings,
            spectrum: forward.make_output_vec(),
            time: forward.make_input_vec(),
            forward,
            inverse,
            window,
            input_history: vec![0.0; SHAPER_FFT],
            output_history: vec![0.0; SHAPER_FFT],
            pending: VecDeque::new(),
            gains: vec![1.0; bins],
            overlap: vec![0.0; SAMPLES_PER_FRAME],
            attack: smoothing_coefficient(settings.attack_milliseconds),
            release: smoothing_coefficient(settings.release_milliseconds),
            floor: 10_f32.powf(settings.floor_decibels / 20.0),
        }
    }

    fn windowed_spectrum(&mut self, history: &[f32]) -> Spectrum {
        for ((sample, value), weight) in self.time.iter_mut().zip(history).zip(&self.window) {
            *sample = value * weight;
        }
        // The buffers come from the plan itself: this cannot fail.
        let _ = self.forward.process(&mut self.time, &mut self.spectrum);
        self.spectrum.clone()
    }

    /// `input` is what `RNNoise` was given, aligned with `frame`, its output; `frame` becomes the
    /// shaped output, one hop later (plus the look-ahead).
    fn process(&mut self, input: &Frame, frame: &mut Frame) {
        self.input_history.copy_within(SAMPLES_PER_FRAME.., 0);
        self.input_history[SAMPLES_PER_FRAME..].copy_from_slice(input);
        self.output_history.copy_within(SAMPLES_PER_FRAME.., 0);
        self.output_history[SAMPLES_PER_FRAME..].copy_from_slice(frame);
        let input_history = std::mem::take(&mut self.input_history);
        let output_history = std::mem::take(&mut self.output_history);
        let input_spectrum = self.windowed_spectrum(&input_history);
        let output_spectrum = self.windowed_spectrum(&output_history);
        self.input_history = input_history;
        self.output_history = output_history;
        let input_power: Vec<f32> = input_spectrum
            .iter()
            .map(realfft::num_complex::Complex::norm_sqr)
            .collect();
        let output_power: Vec<f32> = output_spectrum
            .iter()
            .map(realfft::num_complex::Complex::norm_sqr)
            .collect();
        let bins = input_power.len();
        let raw: Vec<f32> = (0..bins)
            .map(|bin| {
                let range = bin.saturating_sub(SHAPER_SMOOTHING_BINS)
                    ..(bin + SHAPER_SMOOTHING_BINS + 1).min(bins);
                let denoised: f32 = output_power[range.clone()].iter().sum();
                let noisy: f32 = input_power[range].iter().sum();
                (denoised / noisy.max(1e-12)).sqrt().min(1.0)
            })
            .collect();
        self.pending.push_back((input_spectrum, raw));
        if self.pending.len() <= self.settings.lookahead_frames {
            frame.fill(0.0);
            return;
        }
        let wanted: Vec<f32> = (0..bins)
            .map(|bin| {
                self.pending
                    .iter()
                    .map(|(_, gains)| gains[bin])
                    .fold(0.0, f32::max)
            })
            .collect();
        let Some((mut spectrum, _)) = self.pending.pop_front() else {
            return;
        };
        for ((gain, wanted), value) in self.gains.iter_mut().zip(&wanted).zip(spectrum.iter_mut()) {
            let coefficient = if *wanted > *gain {
                self.attack
            } else {
                self.release
            };
            *gain += coefficient * (wanted - *gain);
            *value *= gain.max(self.floor);
        }
        // A real signal's DC and Nyquist bins have no imaginary part.
        spectrum[0].im = 0.0;
        spectrum[bins - 1].im = 0.0;
        let _ = self.inverse.process(&mut spectrum, &mut self.time);
        #[allow(clippy::cast_precision_loss)] // 960
        let scale = 1.0 / SHAPER_FFT as f32;
        for (index, sample) in frame.iter_mut().enumerate() {
            *sample = self.overlap[index] + self.time[index] * self.window[index] * scale;
            self.overlap[index] = self.time[index + SAMPLES_PER_FRAME]
                * self.window[index + SAMPLES_PER_FRAME]
                * scale;
        }
    }
}

/// A biquad from the Audio EQ Cookbook, direct form I.
#[derive(Debug, Clone, Copy)]
struct Section {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

#[derive(Debug, Clone, Copy)]
enum SectionKind {
    HighPass,
    /// Constant 0 dB peak gain.
    BandPass,
}

impl Section {
    fn new(kind: SectionKind, frequency: f32, quality: f32) -> Self {
        #[allow(clippy::cast_precision_loss)] // 48 000
        let omega = std::f32::consts::TAU * frequency / VOICE_SAMPLE_RATE as f32;
        let (sine, cosine) = omega.sin_cos();
        let alpha = sine / (2.0 * quality);
        let a0 = 1.0 + alpha;
        let half_sum = f32::midpoint(1.0, cosine);
        let b = match kind {
            SectionKind::HighPass => [half_sum, -(1.0 + cosine), half_sum],
            SectionKind::BandPass => [alpha, 0.0, -alpha],
        };
        Self {
            b: [b[0] / a0, b[1] / a0, b[2] / a0],
            a: [-2.0 * cosine / a0, (1.0 - alpha) / a0],
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }

    fn process(&mut self, input: f32) -> f32 {
        let output = self.b[0] * input + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [input, self.x[0]];
        self.y = [output, self.y[0]];
        output
    }
}

/// [`DeEsser`] at run time: a 7 kHz band-pass (about 5 to 9 kHz) side chain against the whole
/// signal, both followed with 1 ms attack and 60 ms release; the band is taken back out in
/// proportion to how much it dominates.
struct DeEsserState {
    settings: DeEsser,
    band: Section,
    band_envelope: f32,
    whole_envelope: f32,
    gain: f32,
    attack: f32,
    release: f32,
}

/// Below this band power (-55 dBFS) a hiss is noise, not a sibilant.
const DE_ESSER_FLOOR_POWER: f32 = 3.162e-6;

impl DeEsserState {
    fn new(settings: DeEsser) -> Self {
        Self {
            settings,
            band: Section::new(SectionKind::BandPass, 7_000.0, 1.2),
            band_envelope: 0.0,
            whole_envelope: 0.0,
            gain: 1.0,
            attack: 1.0 - (-1.0 / 48.0_f32).exp(),
            release: 1.0 - (-1.0 / (60.0 * 48.0_f32)).exp(),
        }
    }

    fn process(&mut self, sample: f32) -> f32 {
        let band = self.band.process(sample);
        let (attack, release) = (self.attack, self.release);
        let follow = |envelope: &mut f32, power: f32| {
            let coefficient = if power > *envelope { attack } else { release };
            *envelope += coefficient * (power - *envelope);
        };
        follow(&mut self.band_envelope, band * band);
        follow(&mut self.whole_envelope, sample * sample);
        let ratio = (self.band_envelope / self.whole_envelope.max(1e-12)).max(1e-12);
        let excess = 10.0 * ratio.log10() - self.settings.threshold_decibels;
        let reduction = if excess > 0.0 && self.band_envelope > DE_ESSER_FLOOR_POWER {
            (excess * 0.7).min(self.settings.maximum_reduction_decibels)
        } else {
            0.0
        };
        let wanted = 10_f32.powf(-reduction / 20.0);
        let coefficient = if wanted < self.gain { attack } else { release };
        self.gain += coefficient * (wanted - self.gain);
        sample + (self.gain - 1.0) * band
    }
}

/// [`PostStages`] at run time.
struct PostChain {
    high_pass: Option<Section>,
    de_esser: Option<DeEsserState>,
    fixed_gain: Option<f32>,
    limiter: Option<LookaheadLimiter>,
}

impl PostChain {
    fn new(stages: PostStages) -> Self {
        Self {
            high_pass: stages.high_pass_hertz.map(|hertz| {
                Section::new(
                    SectionKind::HighPass,
                    hertz,
                    std::f32::consts::FRAC_1_SQRT_2,
                )
            }),
            de_esser: stages.de_esser.map(DeEsserState::new),
            fixed_gain: stages
                .fixed_gain_decibels
                .map(|decibels| 10_f32.powf(decibels / 20.0)),
            limiter: stages
                .fixed_gain_decibels
                .map(|_| LookaheadLimiter::new(1.5, 80.0, -1.0)),
        }
    }

    fn process(&mut self, frame: &mut Frame) {
        for sample in frame.iter_mut() {
            if let Some(high_pass) = self.high_pass.as_mut() {
                *sample = high_pass.process(*sample);
            }
            if let Some(de_esser) = self.de_esser.as_mut() {
                *sample = de_esser.process(*sample);
            }
            if let Some(gain) = self.fixed_gain {
                *sample *= gain;
            }
        }
        if let Some(limiter) = self.limiter.as_mut() {
            limiter.process(frame);
        }
    }
}

enum CaptureProcessor {
    Product(Box<VoiceProcessor>),
    Lab(Box<LabProcessor>),
}

impl CaptureProcessor {
    fn new(variant: ChainVariant) -> Self {
        match variant.as_product_settings() {
            Some(settings) => Self::Product(Box::new(VoiceProcessor::new(settings))),
            None => Self::Lab(Box::new(LabProcessor::new(variant))),
        }
    }

    fn analyze_playback(&mut self, frame: &Frame) {
        match self {
            Self::Product(processor) => processor.analyze_playback(frame),
            Self::Lab(processor) => processor.analyze_playback(frame),
        }
    }

    fn process_capture(&mut self, frame: &mut Frame, playback_delay_milliseconds: i32) {
        match self {
            Self::Product(processor) => {
                processor.process_capture(frame, playback_delay_milliseconds);
            }
            Self::Lab(processor) => processor.process_capture(frame, playback_delay_milliseconds),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Gate
// ---------------------------------------------------------------------------------------------

/// When the microphone is transmitted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GateVariant {
    /// The desktop's gate (`input_gate.rs`): closed frames are zeroed at once.
    Product(InputMode),
    /// A prototype: the same threshold, a hold, fades instead of cuts, and an optional look-ahead
    /// that opens before the first loud frame (at the cost of that much latency).
    Smooth {
        threshold_decibels: f32,
        hold_milliseconds: u32,
        fade_in_milliseconds: u32,
        fade_out_milliseconds: u32,
        lookahead_frames: usize,
    },
}

enum Gate {
    Product(InputGate),
    Smooth(SmoothGate),
}

struct SmoothGate {
    threshold_decibels: f32,
    hold_frames: i64,
    fade_in_step: f32,
    fade_out_step: f32,
    delayed: VecDeque<Frame>,
    frames_seen: i64,
    last_loud_frame: Option<i64>,
    gain: f32,
}

fn fade_step(milliseconds: u32) -> f32 {
    #[allow(clippy::cast_precision_loss)] // small
    let samples = (milliseconds as f32 * 48.0).max(1.0);
    1.0 / samples
}

impl SmoothGate {
    /// Takes the newest frame, returns the frame `lookahead` frames older, gated; `false` while
    /// the look-ahead is still filling.
    fn process(&mut self, frame: &mut Frame) -> bool {
        let level = decibels_full_scale(root_mean_square(frame));
        if level >= self.threshold_decibels {
            self.last_loud_frame = Some(self.frames_seen);
        }
        self.delayed.push_back(*frame);
        let lookahead = i64::try_from(self.delayed.len() - 1).unwrap_or(0);
        let output_index = self.frames_seen - lookahead;
        self.frames_seen += 1;
        let Some(delayed) = self.delayed.pop_front() else {
            return false;
        };
        *frame = delayed;
        let is_open = self
            .last_loud_frame
            .is_some_and(|loud| loud >= output_index - self.hold_frames);
        for sample in frame.iter_mut() {
            self.gain = if is_open {
                (self.gain + self.fade_in_step).min(1.0)
            } else {
                (self.gain - self.fade_out_step).max(0.0)
            };
            *sample *= self.gain;
        }
        true
    }
}

impl Gate {
    fn new(variant: GateVariant) -> Self {
        match variant {
            GateVariant::Product(mode) => Self::Product(InputGate::new(mode)),
            GateVariant::Smooth {
                threshold_decibels,
                hold_milliseconds,
                fade_in_milliseconds,
                fade_out_milliseconds,
                lookahead_frames,
            } => {
                let mut delayed = VecDeque::with_capacity(lookahead_frames + 1);
                delayed.extend(std::iter::repeat_n(
                    [0.0; SAMPLES_PER_FRAME],
                    lookahead_frames,
                ));
                Self::Smooth(SmoothGate {
                    threshold_decibels,
                    hold_frames: i64::from(hold_milliseconds.div_ceil(10)),
                    fade_in_step: fade_step(fade_in_milliseconds),
                    fade_out_step: fade_step(fade_out_milliseconds),
                    delayed,
                    frames_seen: 0,
                    last_loud_frame: None,
                    gain: 0.0,
                })
            }
        }
    }

    /// Gates the processed frame in place, as `process_microphone_frame` does; returns whether
    /// it counts as transmitted.
    fn process(&mut self, frame: &mut Frame) -> bool {
        match self {
            Self::Product(gate) => {
                let decibels = decibels_full_scale(root_mean_square(frame));
                let is_open = gate.is_open_for_frame(decibels);
                if !is_open {
                    frame.fill(0.0);
                }
                is_open
            }
            Self::Smooth(gate) => {
                gate.process(frame);
                gate.gain > 0.0
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Opus through raw libopus calls
// ---------------------------------------------------------------------------------------------

/// Opus's coding mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpusApplication {
    Voip,
    Audio,
}

/// The widest band the encoder may code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpusBandwidth {
    Auto,
    Wideband,
    SuperWideband,
    Fullband,
}

/// One encoder configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpusVariant {
    pub bits_per_second: i32,
    /// `None` keeps libopus's default.
    pub complexity: Option<i32>,
    pub application: OpusApplication,
    /// Set as `OPUS_SET_BANDWIDTH` (forced); `Auto` leaves the encoder to decide.
    pub bandwidth: OpusBandwidth,
    pub is_fec_on: bool,
    pub expected_loss_percent: i32,
    pub is_dtx_on: bool,
    /// DRED history in 10 ms units (0: off). Needs `OPUS_DRED` in libopus (this feature).
    pub dred_duration_frames: i32,
}

impl OpusVariant {
    /// What `codec.rs` sets.
    #[must_use]
    pub fn product() -> Self {
        Self {
            bits_per_second: 32_000,
            complexity: None,
            application: OpusApplication::Voip,
            bandwidth: OpusBandwidth::Auto,
            is_fec_on: true,
            expected_loss_percent: 10,
            is_dtx_on: true,
            dred_duration_frames: 0,
        }
    }
}

/// The longest packet libopus writes for one frame (as `codec.rs`).
const MAXIMUM_PACKET_BYTES: usize = 1_275;
/// A packet this short is a DTX frame that is not sent (as `codec.rs`).
const LONGEST_DISCONTINUOUS_TRANSMISSION_PACKET: usize = 2;

struct LabEncoder {
    encoder: *mut ffi::OpusEncoder,
    packet: Vec<u8>,
}

fn opus_result(code: c_int, what: &str) -> Result<c_int, LabError> {
    if code < 0 {
        Err(LabError::new(format!(
            "{what} failed with libopus error {code}"
        )))
    } else {
        Ok(code)
    }
}

impl LabEncoder {
    fn new(variant: &OpusVariant) -> Result<Self, LabError> {
        let application = match variant.application {
            OpusApplication::Voip => ffi::OPUS_APPLICATION_VOIP,
            OpusApplication::Audio => ffi::OPUS_APPLICATION_AUDIO,
        };
        let mut error: c_int = 0;
        // SAFETY: 48 kHz mono with a known application are valid arguments; `error` outlives
        // the call, which only writes it.
        let encoder = unsafe {
            ffi::opus_encoder_create(
                i32::try_from(VOICE_SAMPLE_RATE).unwrap_or(48_000),
                1,
                application,
                &raw mut error,
            )
        };
        if encoder.is_null() || error != ffi::OPUS_OK {
            return Err(LabError::new(format!("opus_encoder_create: {error}")));
        }
        let lab = Self {
            encoder,
            packet: vec![0; MAXIMUM_PACKET_BYTES],
        };
        lab.set(ffi::OPUS_SET_BITRATE_REQUEST, variant.bits_per_second)?;
        lab.set(
            ffi::OPUS_SET_INBAND_FEC_REQUEST,
            c_int::from(variant.is_fec_on),
        )?;
        lab.set(
            ffi::OPUS_SET_PACKET_LOSS_PERC_REQUEST,
            variant.expected_loss_percent,
        )?;
        lab.set(ffi::OPUS_SET_DTX_REQUEST, c_int::from(variant.is_dtx_on))?;
        if let Some(complexity) = variant.complexity {
            lab.set(ffi::OPUS_SET_COMPLEXITY_REQUEST, complexity)?;
        }
        let bandwidth = match variant.bandwidth {
            OpusBandwidth::Auto => None,
            OpusBandwidth::Wideband => Some(ffi::OPUS_BANDWIDTH_WIDEBAND),
            OpusBandwidth::SuperWideband => Some(ffi::OPUS_BANDWIDTH_SUPERWIDEBAND),
            OpusBandwidth::Fullband => Some(ffi::OPUS_BANDWIDTH_FULLBAND),
        };
        if let Some(bandwidth) = bandwidth {
            lab.set(ffi::OPUS_SET_BANDWIDTH_REQUEST, bandwidth)?;
        }
        if variant.dred_duration_frames > 0 {
            lab.set(
                ffi::OPUS_SET_DRED_DURATION_REQUEST,
                variant.dred_duration_frames,
            )?;
        }
        Ok(lab)
    }

    fn set(&self, request: c_int, value: c_int) -> Result<(), LabError> {
        // SAFETY: the encoder is live (dropped only with `self`); every request used here
        // takes one `opus_int32` argument, passed as such.
        let code = unsafe { ffi::opus_encoder_ctl(self.encoder, request, value) };
        opus_result(code, "opus_encoder_ctl").map(|_| ())
    }

    fn get(&self, request: c_int) -> Result<c_int, LabError> {
        let mut value: c_int = 0;
        // SAFETY: the encoder is live; GET requests take one `opus_int32*`, valid for the call.
        let code = unsafe { ffi::opus_encoder_ctl(self.encoder, request, &raw mut value) };
        opus_result(code, "opus_encoder_ctl").map(|_| value)
    }

    fn encode(&mut self, samples: &[f32]) -> Result<Option<&[u8]>, LabError> {
        debug_assert_eq!(samples.len(), SAMPLES_PER_PACKET);
        // SAFETY: `samples` holds one 20 ms mono frame (960 samples, as `frame_size` says);
        // `packet` is writable for the length passed.
        let length = unsafe {
            ffi::opus_encode_float(
                self.encoder,
                samples.as_ptr(),
                c_int::try_from(SAMPLES_PER_PACKET).unwrap_or(960),
                self.packet.as_mut_ptr(),
                i32::try_from(self.packet.len()).unwrap_or(i32::MAX),
            )
        };
        let length = usize::try_from(opus_result(length, "opus_encode_float")?).unwrap_or(0);
        Ok((length > LONGEST_DISCONTINUOUS_TRANSMISSION_PACKET).then(|| &self.packet[..length]))
    }
}

impl Drop for LabEncoder {
    fn drop(&mut self) {
        // SAFETY: created by `opus_encoder_create`, destroyed once.
        unsafe { ffi::opus_encoder_destroy(self.encoder) };
    }
}

/// libopus's own defaults for a fresh encoder: complexity, lookahead (samples) and version.
///
/// # Errors
/// When libopus refuses to create an encoder.
pub fn opus_defaults() -> Result<(i32, i32, String), LabError> {
    let encoder = LabEncoder::new(&OpusVariant::product())?;
    let complexity = encoder.get(ffi::OPUS_GET_COMPLEXITY_REQUEST)?;
    let lookahead = encoder.get(ffi::OPUS_GET_LOOKAHEAD_REQUEST)?;
    // SAFETY: libopus returns a static NUL-terminated string.
    let version = unsafe { std::ffi::CStr::from_ptr(ffi::opus_get_version_string()) }
        .to_string_lossy()
        .into_owned();
    Ok((complexity, lookahead, version))
}

/// A decoder with the complexity `codec.rs` cannot set: 5 turns deep PLC on, 6 adds LACE, 7
/// `NoLACE` (libopus 1.5+), and with DRED read from later packets.
struct LabDecoder {
    decoder: *mut ffi::OpusDecoder,
    dred_decoder: *mut ffi::OpusDREDDecoder,
    dred: *mut ffi::OpusDRED,
    output: Vec<f32>,
}

impl LabDecoder {
    fn new(complexity: i32, is_dred_on: bool) -> Result<Self, LabError> {
        let mut error: c_int = 0;
        // SAFETY: valid rate and channel count; `error` outlives the call.
        let decoder = unsafe {
            ffi::opus_decoder_create(
                i32::try_from(VOICE_SAMPLE_RATE).unwrap_or(48_000),
                1,
                &raw mut error,
            )
        };
        if decoder.is_null() || error != ffi::OPUS_OK {
            return Err(LabError::new(format!("opus_decoder_create: {error}")));
        }
        let mut lab = Self {
            decoder,
            dred_decoder: std::ptr::null_mut(),
            dred: std::ptr::null_mut(),
            output: vec![0.0; MAXIMUM_SAMPLES_PER_OPUS_PACKET],
        };
        if complexity > 0 {
            // SAFETY: live decoder; the request takes one `opus_int32`.
            let code = unsafe {
                ffi::opus_decoder_ctl(lab.decoder, ffi::OPUS_SET_COMPLEXITY_REQUEST, complexity)
            };
            opus_result(code, "OPUS_SET_COMPLEXITY")?;
        }
        if is_dred_on {
            // SAFETY: `error` outlives each call; null results are checked below.
            unsafe {
                lab.dred_decoder = ffi::opus_dred_decoder_create(&raw mut error);
                lab.dred = ffi::opus_dred_alloc(&raw mut error);
            }
            if lab.dred_decoder.is_null() || lab.dred.is_null() {
                return Err(LabError::new("DRED is not compiled into libopus"));
            }
        }
        Ok(lab)
    }

    fn decode_float(&mut self, packet: Option<&[u8]>, frame_size: usize, is_fec: bool) -> usize {
        let (pointer, length) = packet.map_or((std::ptr::null(), 0), |packet| {
            (packet.as_ptr(), i32::try_from(packet.len()).unwrap_or(0))
        });
        // SAFETY: live decoder; `pointer` is null (loss) or `length` readable bytes; `output`
        // holds at least `frame_size` samples (at most 5 760, its length).
        let decoded = unsafe {
            ffi::opus_decode_float(
                self.decoder,
                pointer,
                length,
                self.output.as_mut_ptr(),
                c_int::try_from(frame_size.min(self.output.len())).unwrap_or(0),
                c_int::from(is_fec),
            )
        };
        usize::try_from(decoded).unwrap_or(0)
    }

    /// `VoiceDecoder::decode`, decision for decision.
    fn decode(&mut self, decision: &PlayoutDecision) -> &[f32] {
        let length = match decision {
            PlayoutDecision::Decode(packet) => {
                match self.decode_float(Some(packet), MAXIMUM_SAMPLES_PER_OPUS_PACKET, false) {
                    0 => self.conceal(),
                    length => length,
                }
            }
            PlayoutDecision::RecoverFromNextPacket(next_packet) => {
                match self.decode_float(Some(next_packet), SAMPLES_PER_PACKET, true) {
                    0 => self.conceal(),
                    length => length,
                }
            }
            PlayoutDecision::Conceal => self.conceal(),
            PlayoutDecision::Silence => {
                self.output[..SAMPLES_PER_PACKET].fill(0.0);
                SAMPLES_PER_PACKET
            }
        };
        &self.output[..length]
    }

    fn conceal(&mut self) -> usize {
        match self.decode_float(None, SAMPLES_PER_PACKET, false) {
            0 => {
                self.output[..SAMPLES_PER_PACKET].fill(0.0);
                SAMPLES_PER_PACKET
            }
            length => length,
        }
    }

    /// The lost 20 ms that starts `offset_samples` before `later_packet`, from its DRED; `None`
    /// when the packet carries no DRED reaching that far back.
    fn decode_from_dred(&mut self, later_packet: &[u8], offset_samples: u64) -> Option<&[f32]> {
        if self.dred.is_null() {
            return None;
        }
        let offset = i32::try_from(offset_samples).ok()?;
        let mut dred_end: c_int = 0;
        // SAFETY: live DRED decoder and state; the packet is readable for its length.
        let available = unsafe {
            ffi::opus_dred_parse(
                self.dred_decoder,
                self.dred,
                later_packet.as_ptr(),
                i32::try_from(later_packet.len()).ok()?,
                MAXIMUM_DRED_SAMPLES,
                i32::try_from(VOICE_SAMPLE_RATE).ok()?,
                &raw mut dred_end,
                0,
            )
        };
        if available <= 0 || offset > available {
            return None;
        }
        // SAFETY: live decoder and parsed DRED state; `output` holds 960 samples or more.
        let decoded = unsafe {
            ffi::opus_decoder_dred_decode_float(
                self.decoder,
                self.dred,
                offset,
                self.output.as_mut_ptr(),
                i32::try_from(SAMPLES_PER_PACKET).ok()?,
            )
        };
        let decoded = usize::try_from(decoded).ok().filter(|length| *length > 0)?;
        Some(&self.output[..decoded])
    }
}

impl Drop for LabDecoder {
    fn drop(&mut self) {
        // SAFETY: each pointer was created by its libopus constructor and is freed once; null
        // ones were never created.
        unsafe {
            if !self.dred.is_null() {
                ffi::opus_dred_free(self.dred);
            }
            if !self.dred_decoder.is_null() {
                ffi::opus_dred_decoder_destroy(self.dred_decoder);
            }
            ffi::opus_decoder_destroy(self.decoder);
        }
    }
}

enum Encoder {
    Product(Box<VoiceEncoder>),
    Lab(LabEncoder),
}

impl Encoder {
    fn new(variant: &OpusVariant) -> Result<Self, LabError> {
        if *variant == OpusVariant::product() {
            VoiceEncoder::new()
                .map(|encoder| Self::Product(Box::new(encoder)))
                .map_err(|error| LabError::new(error.to_string()))
        } else {
            LabEncoder::new(variant).map(Self::Lab)
        }
    }

    fn encode(&mut self, samples: &[f32]) -> Result<Option<Vec<u8>>, LabError> {
        match self {
            Self::Product(encoder) => encoder
                .encode(samples)
                .map(|packet| packet.map(<[u8]>::to_vec))
                .map_err(|error| LabError::new(error.to_string())),
            Self::Lab(encoder) => encoder
                .encode(samples)
                .map(|packet| packet.map(<[u8]>::to_vec)),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Receive side
// ---------------------------------------------------------------------------------------------

/// What the receive side did, decision by decision.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DecisionCounts {
    pub decoded: usize,
    pub recovered_by_fec: usize,
    pub recovered_by_dred: usize,
    pub concealed: usize,
    pub silence: usize,
}

/// `ReceiveSlot` rebuilt around `LabDecoder`, so the decoder's complexity and DRED can change.
struct LabReceive {
    jitter_buffer: JitterBuffer,
    steering: DriftSteering,
    decoder: LabDecoder,
    resampler: StreamResampler,
    decoded: VecDeque<f32>,
    /// Every packet pushed, by RTP time, to find the lost packet's successors for DRED.
    arrived: BTreeMap<u64, Arc<[u8]>>,
    /// The RTP time of the next audio, as far as the decisions tell.
    cursor: Option<u64>,
    counts: DecisionCounts,
}

impl LabReceive {
    fn new(complexity: i32, is_dred_on: bool) -> Result<Self, LabError> {
        Ok(Self {
            jitter_buffer: JitterBuffer::default(),
            steering: DriftSteering::default(),
            decoder: LabDecoder::new(complexity, is_dred_on)?,
            resampler: new_steering_resampler()?,
            decoded: VecDeque::with_capacity(4 * SAMPLES_PER_PACKET),
            arrived: BTreeMap::new(),
            cursor: None,
            counts: DecisionCounts::default(),
        })
    }

    fn push(&mut self, rtp_timestamp: u64, arrival_samples: u64, payload: Arc<[u8]>) {
        let duration = packet_duration_samples(&payload);
        self.arrived.insert(rtp_timestamp, payload.clone());
        self.jitter_buffer
            .push(rtp_timestamp, arrival_samples, payload, duration);
    }

    /// `ReceiveSlot::render`, with DRED tried before Opus's own concealment.
    fn render(&mut self, output: &mut Frame) -> Result<bool, LabError> {
        if self.jitter_buffer.is_idle() && self.decoded.len() < SAMPLES_PER_FRAME {
            self.decoded.clear();
            return Ok(false);
        }
        while self.decoded.len() < SAMPLES_PER_FRAME {
            let decision = self.jitter_buffer.next();
            count_decision(&mut self.counts, &decision);
            let lost_timestamp = self.advance_cursor(&decision);
            let dred = match (&decision, lost_timestamp) {
                (PlayoutDecision::Conceal, Some(lost)) => self
                    .arrived
                    .range(lost + 1..)
                    .next()
                    .map(|(timestamp, packet)| (timestamp - lost, packet.clone())),
                _ => None,
            };
            let from_dred = dred.and_then(|(offset, packet)| {
                self.decoder
                    .decode_from_dred(&packet, offset)
                    .map(<[f32]>::to_vec)
            });
            let samples = if let Some(samples) = from_dred {
                self.counts.concealed -= 1;
                self.counts.recovered_by_dred += 1;
                samples
            } else {
                self.decoder.decode(&decision).to_vec()
            };
            let ratio = self.steering.update(
                self.jitter_buffer.depth_samples(),
                self.jitter_buffer.target_delay_samples(),
            );
            self.resampler
                .set_relative_ratio(ratio)
                .map_err(|error| LabError::new(error.to_string()))?;
            self.resampler
                .process(&samples, &mut self.decoded)
                .map_err(|error| LabError::new(error.to_string()))?;
        }
        for (sample, decoded) in output
            .iter_mut()
            .zip(self.decoded.drain(..SAMPLES_PER_FRAME))
        {
            *sample = decoded;
        }
        Ok(true)
    }

    /// Follows the playout point through the decisions; returns the RTP time of a lost packet.
    fn advance_cursor(&mut self, decision: &PlayoutDecision) -> Option<u64> {
        if let PlayoutDecision::Decode(payload) = decision {
            let played = self
                .arrived
                .iter()
                .find(|(_, packet)| Arc::ptr_eq(packet, payload))
                .map(|(timestamp, _)| *timestamp);
            if let Some(timestamp) = played {
                self.cursor = Some(timestamp + PACKET_SAMPLES_U64);
                // Packets before the one played are no longer needed.
                self.arrived = self.arrived.split_off(&timestamp);
            }
            return None;
        }
        let lost = self.cursor?;
        self.cursor = Some(lost + PACKET_SAMPLES_U64);
        Some(lost)
    }
}

const PACKET_SAMPLES_U64: u64 = SAMPLES_PER_PACKET as u64;

fn count_decision(counts: &mut DecisionCounts, decision: &PlayoutDecision) {
    match decision {
        PlayoutDecision::Decode(_) => counts.decoded += 1,
        PlayoutDecision::RecoverFromNextPacket(_) => counts.recovered_by_fec += 1,
        PlayoutDecision::Conceal => counts.concealed += 1,
        PlayoutDecision::Silence => counts.silence += 1,
    }
}

/// The receive slot's drift-steering resampler, as `ReceiveSlot::new` builds it.
fn new_steering_resampler() -> Result<StreamResampler, LabError> {
    StreamResampler::new(
        VOICE_SAMPLE_RATE,
        VOICE_SAMPLE_RATE,
        SAMPLES_PER_PACKET,
        Interpolation::Sinc,
        MAXIMUM_STEERING_RATIO,
    )
    .map_err(|error| LabError::new(error.to_string()))
}

enum Receive {
    Product(Box<ReceiveSlot>),
    Lab(Box<LabReceive>),
}

impl Receive {
    fn new(decoder_complexity: i32, is_dred_on: bool) -> Result<Self, LabError> {
        if decoder_complexity == 0 && !is_dred_on {
            ReceiveSlot::new(Mid::from("lab"), ReceiveSlotKind::Voice)
                .map(|slot| Self::Product(Box::new(slot)))
                .map_err(|error| LabError::new(error.to_string()))
        } else {
            LabReceive::new(decoder_complexity, is_dred_on).map(|lab| Self::Lab(Box::new(lab)))
        }
    }

    fn push(&mut self, rtp_timestamp: u64, arrival_samples: u64, payload: Arc<[u8]>) {
        match self {
            Self::Product(slot) => slot.push_for_lab(rtp_timestamp, arrival_samples, payload),
            Self::Lab(lab) => lab.push(rtp_timestamp, arrival_samples, payload),
        }
    }

    fn render(&mut self, output: &mut Frame) -> Result<bool, LabError> {
        match self {
            Self::Product(slot) => slot
                .render(output)
                .map_err(|error| LabError::new(error.to_string())),
            Self::Lab(lab) => lab.render(output),
        }
    }

    fn counts(&self) -> Option<DecisionCounts> {
        match self {
            Self::Product(_) => None,
            Self::Lab(lab) => Some(lab.counts),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Network
// ---------------------------------------------------------------------------------------------

/// Which packets the network drops.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LossModel {
    None,
    /// Each packet independently.
    Random {
        loss_fraction: f64,
    },
    /// Gilbert-Elliott: a good state that loses nothing and a bad state that loses everything,
    /// with this average loss and mean burst length.
    Bursts {
        loss_fraction: f64,
        mean_burst_packets: f64,
    },
}

/// The path from sender to receiver.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NetworkVariant {
    pub loss: LossModel,
    /// Each packet's extra delay is `jitter * |N(0, 1)|` on top of the base delay.
    pub jitter_milliseconds: f64,
    pub base_delay_milliseconds: f64,
    /// The sender's sound card running this much faster than the receiver's.
    pub sender_clock_ppm: f64,
    pub seed: u64,
}

impl NetworkVariant {
    #[must_use]
    pub fn perfect() -> Self {
        Self {
            loss: LossModel::None,
            jitter_milliseconds: 0.0,
            base_delay_milliseconds: 20.0,
            sender_clock_ppm: 0.0,
            seed: 1,
        }
    }
}

/// `SplitMix64`: small, seeded, the same on every machine.
struct Random(u64);

impl Random {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    /// Uniform in `[0, 1)`.
    fn unit(&mut self) -> f64 {
        #[allow(clippy::cast_precision_loss)] // 53 bits are exact
        let value = (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64;
        value
    }

    /// Box-Muller.
    fn gaussian(&mut self) -> f64 {
        let first = self.unit().max(f64::MIN_POSITIVE);
        let second = self.unit();
        (-2.0 * first.ln()).sqrt() * (std::f64::consts::TAU * second).cos()
    }
}

struct LossProcess {
    model: LossModel,
    is_bad: bool,
}

impl LossProcess {
    fn is_lost(&mut self, random: &mut Random) -> bool {
        match self.model {
            LossModel::None => false,
            LossModel::Random { loss_fraction } => random.unit() < loss_fraction,
            LossModel::Bursts {
                loss_fraction,
                mean_burst_packets,
            } => {
                let leave_bad = 1.0 / mean_burst_packets.max(1.0);
                let enter_bad = loss_fraction * leave_bad / (1.0 - loss_fraction).max(1e-9);
                self.is_bad = if self.is_bad {
                    random.unit() >= leave_bad
                } else {
                    random.unit() < enter_bad
                };
                self.is_bad
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The whole path
// ---------------------------------------------------------------------------------------------

/// Opus, the network and the receive side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CodecPath {
    pub opus: OpusVariant,
    /// 0 is what the desktop runs; 5 deep PLC; 6 LACE; 7 `NoLACE`.
    pub decoder_complexity: i32,
    pub is_dred_on: bool,
    pub network: NetworkVariant,
}

/// One run of the bench.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PipelineVariant {
    pub chain: ChainVariant,
    pub gate: GateVariant,
    /// `None` stops after the gate: what would be encoded.
    pub codec: Option<CodecPath>,
}

/// What a run gives back.
#[derive(Debug, Clone, Default)]
pub struct PipelineOutput {
    /// After the chain and the gate, what the encoder is given.
    pub processed: Vec<f32>,
    /// What the receiver plays, from its first frame (its leading silence is the latency).
    pub received: Vec<f32>,
    /// Per 10 ms frame: the chain and the gate.
    pub processing_nanoseconds: Vec<u64>,
    /// Per 20 ms packet.
    pub encoding_nanoseconds: Vec<u64>,
    /// Per 10 ms frame played: jitter buffer, decoder and steering.
    pub receiving_nanoseconds: Vec<u64>,
    pub packets_encoded: usize,
    pub packets_sent: usize,
    pub packets_lost: usize,
    pub payload_bytes: usize,
    /// Only for the rebuilt receive side (`decoder_complexity > 0` or DRED).
    pub decisions: Option<DecisionCounts>,
}

fn elapsed_nanoseconds(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// Runs a microphone recording (48 kHz mono) through one variant. `far_end`, when given, is what
/// the speakers play at the same time (the echo canceller's reference); `playback_delay` is the
/// delay hint the engine would give the canceller.
///
/// # Errors
/// When a codec or resampler fails.
pub fn run_pipeline(
    variant: &PipelineVariant,
    microphone: &[f32],
    far_end: Option<&[f32]>,
    playback_delay_milliseconds: i32,
) -> Result<PipelineOutput, LabError> {
    let mut processor = CaptureProcessor::new(variant.chain);
    let mut gate = Gate::new(variant.gate);
    let mut output = PipelineOutput::default();
    let frame_count = microphone.len() / SAMPLES_PER_FRAME;
    output.processed.reserve(frame_count * SAMPLES_PER_FRAME);
    let silence = [0.0; SAMPLES_PER_FRAME];
    for index in 0..frame_count {
        let range = index * SAMPLES_PER_FRAME..(index + 1) * SAMPLES_PER_FRAME;
        let mut far = silence;
        if let Some(far_samples) = far_end.and_then(|far_end| far_end.get(range.clone())) {
            far.copy_from_slice(far_samples);
        }
        let mut frame = [0.0; SAMPLES_PER_FRAME];
        frame.copy_from_slice(&microphone[range]);
        let start = Instant::now();
        processor.analyze_playback(&far);
        processor.process_capture(&mut frame, playback_delay_milliseconds);
        gate.process(&mut frame);
        output
            .processing_nanoseconds
            .push(elapsed_nanoseconds(start));
        output.processed.extend_from_slice(&frame);
    }
    if let Some(codec) = variant.codec {
        run_codec(&codec, &mut output)?;
    }
    Ok(output)
}

struct SentPacket {
    rtp_timestamp: u64,
    arrival_samples: u64,
    payload: Arc<[u8]>,
}

fn run_codec(codec: &CodecPath, output: &mut PipelineOutput) -> Result<(), LabError> {
    let sent = send(codec, output)?;
    let mut receive = Receive::new(codec.decoder_complexity, codec.is_dred_on)?;
    let frames = output.processed.len() / SAMPLES_PER_FRAME + DRAIN_FRAMES;
    play(&sent, frames, &mut receive, output)?;
    output.decisions = receive.counts();
    Ok(())
}

/// Encodes what was processed and puts each packet through the network: the packets that
/// arrive, in arrival order.
fn send(codec: &CodecPath, output: &mut PipelineOutput) -> Result<Vec<SentPacket>, LabError> {
    let mut encoder = Encoder::new(&codec.opus)?;
    let mut random = Random(codec.network.seed);
    let mut loss = LossProcess {
        model: codec.network.loss,
        is_bad: false,
    };
    let sample_rate = f64::from(VOICE_SAMPLE_RATE);
    let mut sent = Vec::new();
    for (index, packet) in output
        .processed
        .as_chunks::<SAMPLES_PER_PACKET>()
        .0
        .iter()
        .enumerate()
    {
        let start = Instant::now();
        let payload = encoder.encode(packet)?;
        output.encoding_nanoseconds.push(elapsed_nanoseconds(start));
        output.packets_encoded += 1;
        let Some(payload) = payload else {
            continue;
        };
        output.payload_bytes += payload.len();
        output.packets_sent += 1;
        if loss.is_lost(&mut random) {
            output.packets_lost += 1;
            continue;
        }
        #[allow(clippy::cast_precision_loss)] // packet counts are small
        let send_seconds = index as f64 * SAMPLES_PER_PACKET as f64
            / sample_rate
            / (1.0 + codec.network.sender_clock_ppm * 1e-6);
        let delay_seconds = (codec.network.base_delay_milliseconds
            + codec.network.jitter_milliseconds * random.gaussian().abs())
            / 1_000.0;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // positive, small
        let arrival_samples = ((send_seconds + delay_seconds) * sample_rate).round() as u64;
        sent.push(SentPacket {
            rtp_timestamp: FIRST_RTP_TIMESTAMP + (index * SAMPLES_PER_PACKET) as u64,
            arrival_samples,
            payload: Arc::from(payload),
        });
    }
    sent.sort_by_key(|packet| packet.arrival_samples);
    Ok(sent)
}

/// The receiver's clock: a frame is played every 10 ms; packets that arrived meanwhile are
/// pushed first, as `receive_packets` runs before `mix_one_frame`.
fn play(
    sent: &[SentPacket],
    frames: usize,
    receive: &mut Receive,
    output: &mut PipelineOutput,
) -> Result<(), LabError> {
    output.received.reserve(frames * SAMPLES_PER_FRAME);
    let mut next_packet = 0;
    for tick in 0..frames {
        let now = ((tick + 1) * SAMPLES_PER_FRAME) as u64;
        while let Some(packet) = sent.get(next_packet)
            && packet.arrival_samples <= now
        {
            receive.push(
                packet.rtp_timestamp,
                packet.arrival_samples,
                packet.payload.clone(),
            );
            next_packet += 1;
        }
        let mut frame = [0.0; SAMPLES_PER_FRAME];
        let start = Instant::now();
        if !receive.render(&mut frame)? {
            frame.fill(0.0);
        }
        output
            .receiving_nanoseconds
            .push(elapsed_nanoseconds(start));
        output.received.extend_from_slice(&frame);
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Mixing
// ---------------------------------------------------------------------------------------------

/// What keeps the speakers' mix under full scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LimiterVariant {
    /// None: the device's conversion clips at full scale.
    Clip,
    /// The desktop's `PeakLimiter`: instant attack, 50 ms release, -1 dBFS ceiling.
    Product,
    /// A prototype: the gain starts falling `lookahead` before a peak and reaches it smoothly.
    Lookahead {
        lookahead_milliseconds: f32,
        release_milliseconds: f32,
        ceiling_decibels: f32,
    },
}

struct LookaheadLimiter {
    ceiling: f32,
    lookahead: usize,
    release_coefficient: f32,
    delay: VecDeque<f32>,
    /// The gain each sample of the window needs, for the running minimum.
    needed: VecDeque<f32>,
    /// The minimum's moving average, over `lookahead` samples.
    average_window: VecDeque<f32>,
    average_sum: f32,
    gain: f32,
}

impl LookaheadLimiter {
    fn new(lookahead_milliseconds: f32, release_milliseconds: f32, ceiling_decibels: f32) -> Self {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // small, positive
        let lookahead = (lookahead_milliseconds * 48.0).round().max(1.0) as usize;
        Self {
            ceiling: 10_f32.powf(ceiling_decibels / 20.0),
            lookahead,
            release_coefficient: (-1.0 / (release_milliseconds.max(0.1) * 48.0)).exp(),
            delay: std::iter::repeat_n(0.0, lookahead).collect(),
            needed: std::iter::repeat_n(1.0, lookahead + 1).collect(),
            #[allow(clippy::cast_precision_loss)]
            average_sum: lookahead as f32,
            average_window: std::iter::repeat_n(1.0, lookahead).collect(),
            gain: 1.0,
        }
    }

    fn process(&mut self, samples: &mut [f32]) {
        for sample in samples {
            let level = sample.abs();
            self.needed.pop_front();
            self.needed.push_back(if level > self.ceiling {
                self.ceiling / level
            } else {
                1.0
            });
            let minimum = self.needed.iter().copied().fold(1.0_f32, f32::min);
            self.average_sum += minimum - self.average_window.pop_front().unwrap_or(1.0);
            self.average_window.push_back(minimum);
            #[allow(clippy::cast_precision_loss)]
            let smoothed = self.average_sum / self.lookahead as f32;
            self.gain = if smoothed < self.gain {
                smoothed
            } else {
                smoothed + self.release_coefficient * (self.gain - smoothed)
            };
            self.delay.push_back(*sample);
            *sample = self.delay.pop_front().unwrap_or(0.0) * self.gain;
        }
    }
}

/// A mix and how often it went over full scale before its limiter.
#[derive(Debug, Clone, Default)]
pub struct MixOutput {
    pub mixed: Vec<f32>,
    pub samples_over_full_scale_before_limiter: usize,
    pub nanoseconds_per_frame: Vec<u64>,
}

/// Mixes received voices (48 kHz) as `mix_one_frame` does: each times its gain, then the limiter.
#[must_use]
pub fn mix_voices(voices: &[Vec<f32>], gains: &[f32], limiter: LimiterVariant) -> MixOutput {
    let frames = voices.iter().map(Vec::len).max().unwrap_or(0) / SAMPLES_PER_FRAME;
    let mut product = PeakLimiter::default();
    let mut lookahead = match limiter {
        LimiterVariant::Lookahead {
            lookahead_milliseconds,
            release_milliseconds,
            ceiling_decibels,
        } => Some(LookaheadLimiter::new(
            lookahead_milliseconds,
            release_milliseconds,
            ceiling_decibels,
        )),
        LimiterVariant::Clip | LimiterVariant::Product => None,
    };
    let mut output = MixOutput::default();
    for index in 0..frames {
        let range = index * SAMPLES_PER_FRAME..(index + 1) * SAMPLES_PER_FRAME;
        let start = Instant::now();
        let mut mix = [0.0; SAMPLES_PER_FRAME];
        for (voice, gain) in voices.iter().zip(gains) {
            let mut source = [0.0; SAMPLES_PER_FRAME];
            if let Some(samples) = voice.get(range.clone()) {
                source.copy_from_slice(samples);
            }
            mix_into(&mut mix, &source, *gain);
        }
        output.samples_over_full_scale_before_limiter +=
            mix.iter().filter(|sample| sample.abs() > 1.0).count();
        match (limiter, lookahead.as_mut()) {
            (LimiterVariant::Product, _) => product.process(&mut mix),
            (_, Some(limiter)) => limiter.process(&mut mix),
            _ => {}
        }
        for sample in &mut mix {
            *sample = sample.clamp(-1.0, 1.0);
        }
        output
            .nanoseconds_per_frame
            .push(elapsed_nanoseconds(start));
        output.mixed.extend_from_slice(&mix);
    }
    output
}

// ---------------------------------------------------------------------------------------------
// Resampling
// ---------------------------------------------------------------------------------------------

/// `resampling.rs`'s interpolations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabInterpolation {
    Sinc,
    Cubic,
}

/// Converts a whole signal with the engine's `StreamResampler`, fed `chunk_frames` at a time as
/// the devices feed it; `relative_ratio` other than 1 is drift steering held steady.
///
/// # Errors
/// When the resampler cannot be built for these rates.
pub fn resample(
    input: &[f32],
    input_rate: u32,
    output_rate: u32,
    interpolation: LabInterpolation,
    chunk_frames: usize,
    relative_ratio: f64,
) -> Result<Vec<f32>, LabError> {
    let interpolation = match interpolation {
        LabInterpolation::Sinc => Interpolation::Sinc,
        LabInterpolation::Cubic => Interpolation::Cubic,
    };
    let maximum_relative_ratio = if (relative_ratio - 1.0).abs() > f64::EPSILON {
        MAXIMUM_STEERING_RATIO
    } else {
        1.0
    };
    let to_error = |error: crate::resampling::ResamplingError| LabError::new(error.to_string());
    let mut resampler = StreamResampler::new(
        input_rate,
        output_rate,
        chunk_frames,
        interpolation,
        maximum_relative_ratio,
    )
    .map_err(to_error)?;
    if maximum_relative_ratio > 1.0 {
        resampler
            .set_relative_ratio(relative_ratio)
            .map_err(to_error)?;
    }
    let mut output = VecDeque::new();
    for chunk in input.chunks(chunk_frames) {
        resampler.process(chunk, &mut output).map_err(to_error)?;
    }
    Ok(output.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A voice-like test signal: a gliding harmonic tone with syllable-rate bursts and pauses,
    /// over a little noise (deterministic).
    fn test_voice(seconds: usize) -> Vec<f32> {
        let mut random = Random(7);
        (0..seconds * 48_000)
            .map(|index| {
                #[allow(clippy::cast_precision_loss)]
                let time = index as f32 / 48_000.0;
                let envelope = ((time * 4.0 * std::f32::consts::TAU).sin().max(0.0))
                    * if (time * 0.7).fract() < 0.6 { 1.0 } else { 0.0 };
                let pitch = 140.0 + 30.0 * (time * 1.3).sin();
                let voiced: f32 = (1..8)
                    .map(|harmonic| {
                        #[allow(clippy::cast_precision_loss)]
                        let harmonic = harmonic as f32;
                        (std::f32::consts::TAU * pitch * harmonic * time).sin() / harmonic
                    })
                    .sum();
                #[allow(clippy::cast_possible_truncation)]
                let noise = (random.unit() as f32 - 0.5) * 0.004;
                voiced * envelope * 0.2 + noise
            })
            .collect()
    }

    fn assert_same(lab: &[f32], product: &[f32]) {
        assert_eq!(lab.len(), product.len());
        let differing = lab
            .iter()
            .zip(product)
            .filter(|(left, right)| left.to_bits() != right.to_bits())
            .count();
        assert_eq!(
            differing, 0,
            "the re-assembled chain differs from the desktop's"
        );
    }

    #[test]
    fn the_rebuilt_chain_set_like_the_desktop_gives_the_desktops_output() {
        let voice = test_voice(3);
        let far_end: Vec<f32> = test_voice(3)
            .iter()
            .rev()
            .map(|sample| sample * 0.5)
            .collect();
        for denoiser in [
            Denoiser::Off,
            Denoiser::RnNoise,
            Denoiser::WebRtc(WebRtcLevel::Moderate),
        ] {
            let variant = ChainVariant {
                denoiser,
                ..ChainVariant::product()
            };
            let mut product = CaptureProcessor::new(variant);
            assert!(matches!(product, CaptureProcessor::Product(_)));
            let mut lab = LabProcessor::new(variant);
            for (microphone, far) in voice
                .as_chunks::<SAMPLES_PER_FRAME>()
                .0
                .iter()
                .zip(far_end.as_chunks::<SAMPLES_PER_FRAME>().0)
            {
                let mut far_frame = [0.0; SAMPLES_PER_FRAME];
                far_frame.copy_from_slice(far);
                let mut product_frame = [0.0; SAMPLES_PER_FRAME];
                product_frame.copy_from_slice(microphone);
                let mut lab_frame = product_frame;
                product.analyze_playback(&far_frame);
                product.process_capture(&mut product_frame, 40);
                lab.analyze_playback(&far_frame);
                lab.process_capture(&mut lab_frame, 40);
                assert_same(&lab_frame, &product_frame);
            }
        }
    }

    #[test]
    fn the_raw_encoder_set_like_the_desktop_writes_the_desktops_packets() {
        let voice = test_voice(2);
        let mut product = VoiceEncoder::new().unwrap();
        let mut lab = LabEncoder::new(&OpusVariant::product()).unwrap();
        for packet in voice.as_chunks::<SAMPLES_PER_PACKET>().0 {
            assert_eq!(
                lab.encode(packet).unwrap().map(<[u8]>::to_vec),
                product.encode(packet).unwrap().map(<[u8]>::to_vec)
            );
        }
    }

    #[test]
    fn the_rebuilt_receive_side_at_complexity_zero_plays_what_the_desktop_plays() {
        let voice = test_voice(4);
        let codec = |decoder_complexity| PipelineVariant {
            chain: ChainVariant {
                is_echo_cancellation_on: false,
                denoiser: Denoiser::Off,
                gain_control: None,
                ..ChainVariant::product()
            },
            gate: GateVariant::Product(InputMode::default()),
            codec: Some(CodecPath {
                opus: OpusVariant::product(),
                decoder_complexity,
                is_dred_on: false,
                network: NetworkVariant {
                    loss: LossModel::Bursts {
                        loss_fraction: 0.1,
                        mean_burst_packets: 2.0,
                    },
                    jitter_milliseconds: 20.0,
                    sender_clock_ppm: 100.0,
                    ..NetworkVariant::perfect()
                },
            }),
        };
        let product = run_pipeline(&codec(0), &voice, None, 0).unwrap();
        assert!(product.packets_lost > 0, "the network loses packets");
        let path = codec(0).codec.unwrap();
        let mut lab = PipelineOutput {
            processed: product.processed.clone(),
            ..PipelineOutput::default()
        };
        let sent = send(&path, &mut lab).unwrap();
        let mut receive = Receive::Lab(Box::new(LabReceive::new(0, false).unwrap()));
        let frames = lab.processed.len() / SAMPLES_PER_FRAME + DRAIN_FRAMES;
        play(&sent, frames, &mut receive, &mut lab).unwrap();
        assert_same(&lab.received, &product.received);
    }

    #[test]
    fn deep_concealment_and_dred_run_and_change_the_lost_audio() {
        let voice = test_voice(4);
        let variant = |decoder_complexity, dred: bool| PipelineVariant {
            chain: ChainVariant {
                is_echo_cancellation_on: false,
                denoiser: Denoiser::Off,
                gain_control: None,
                ..ChainVariant::product()
            },
            gate: GateVariant::Product(InputMode::default()),
            codec: Some(CodecPath {
                // libopus spends nothing on DRED at 32 kbit/s.
                opus: OpusVariant {
                    bits_per_second: 64_000,
                    dred_duration_frames: if dred { 20 } else { 0 },
                    ..OpusVariant::product()
                },
                decoder_complexity,
                is_dred_on: dred,
                network: NetworkVariant {
                    loss: LossModel::Bursts {
                        loss_fraction: 0.2,
                        mean_burst_packets: 3.0,
                    },
                    ..NetworkVariant::perfect()
                },
            }),
        };
        let classic = run_pipeline(&variant(0, false), &voice, None, 0).unwrap();
        let deep = run_pipeline(&variant(5, false), &voice, None, 0).unwrap();
        assert_eq!(classic.received.len(), deep.received.len());
        assert!(
            classic.received != deep.received,
            "deep PLC changes concealment"
        );
        let dred = run_pipeline(&variant(5, true), &voice, None, 0).unwrap();
        let counts = dred.decisions.unwrap();
        assert!(counts.recovered_by_dred > 0, "{counts:?}");
    }

    #[test]
    fn the_smooth_gate_opens_before_a_word_with_lookahead_and_fades() {
        let mut gate = Gate::new(GateVariant::Smooth {
            threshold_decibels: -40.0,
            hold_milliseconds: 100,
            fade_in_milliseconds: 5,
            fade_out_milliseconds: 50,
            lookahead_frames: 2,
        });
        let quiet = [0.0; SAMPLES_PER_FRAME];
        let loud = [0.5; SAMPLES_PER_FRAME];
        let mut outputs = Vec::new();
        for input in [quiet, quiet, quiet, loud, loud, quiet] {
            let mut frame = input;
            gate.process(&mut frame);
            outputs.push(frame);
        }
        // Output frame 3 is input frame 1 (silent) but the gate is already opening for frame 3.
        assert!(
            outputs[5][SAMPLES_PER_FRAME - 1] > 0.49,
            "the first loud frame passes whole"
        );
    }

    #[test]
    fn the_lookahead_limiter_keeps_peaks_under_its_ceiling() {
        let loud: Vec<f32> = (0..48_000)
            .map(|index| {
                #[allow(clippy::cast_precision_loss)]
                let time = index as f32 / 48_000.0;
                (std::f32::consts::TAU * 220.0 * time).sin() * 2.5
            })
            .collect();
        let mixed = mix_voices(
            &[loud],
            &[1.0],
            LimiterVariant::Lookahead {
                lookahead_milliseconds: 2.0,
                release_milliseconds: 80.0,
                ceiling_decibels: -1.0,
            },
        );
        let ceiling = 10_f32.powf(-1.0 / 20.0);
        assert!(
            mixed
                .mixed
                .iter()
                .all(|sample| sample.abs() <= ceiling + 1e-4)
        );
        assert!(mixed.samples_over_full_scale_before_limiter > 0);
    }

    #[test]
    fn the_spectral_shaper_with_a_0_db_floor_gives_its_input_back_one_hop_late() {
        let voice = test_voice(1);
        let mut shaper = SpectralShaper::new(SpectralShaping {
            floor_decibels: 0.0,
            attack_milliseconds: 0.0,
            release_milliseconds: 100.0,
            lookahead_frames: 0,
        });
        let mut output = Vec::new();
        for input in voice.as_chunks::<SAMPLES_PER_FRAME>().0 {
            let mut denoised = [0.0; SAMPLES_PER_FRAME];
            shaper.process(input, &mut denoised);
            output.extend_from_slice(&denoised);
        }
        let error = voice
            .iter()
            .zip(&output[SAMPLES_PER_FRAME..])
            .map(|(input, output)| (input - output).abs())
            .fold(0.0, f32::max);
        assert!(error < 1e-4, "{error}");
    }

    #[test]
    fn the_de_esser_lowers_a_sibilant_and_leaves_a_vowel() {
        let tone = |frequency: f32| -> Vec<f32> {
            (0..9_600)
                .map(|index| {
                    #[allow(clippy::cast_precision_loss)]
                    let time = index as f32 / 48_000.0;
                    (std::f32::consts::TAU * frequency * time).sin() * 0.3
                })
                .collect()
        };
        let mut post = PostChain::new(PostStages {
            de_esser: Some(DeEsser {
                threshold_decibels: -6.0,
                maximum_reduction_decibels: 6.0,
            }),
            ..PostStages::default()
        });
        let level = |frequency: f32, post: &mut PostChain| {
            let mut samples = tone(frequency);
            for frame in samples.as_chunks_mut::<SAMPLES_PER_FRAME>().0 {
                post.process(frame);
            }
            root_mean_square(&samples[4_800..])
        };
        assert!(level(300.0, &mut post) > 0.2, "a vowel keeps its level");
        assert!(level(7_000.0, &mut post) < 0.2, "a sibilant is lowered");
    }

    #[test]
    fn gilbert_elliott_losses_average_their_target() {
        let mut random = Random(3);
        let mut loss = LossProcess {
            model: LossModel::Bursts {
                loss_fraction: 0.1,
                mean_burst_packets: 3.0,
            },
            is_bad: false,
        };
        let dropped = (0..200_000).filter(|_| loss.is_lost(&mut random)).count();
        assert!((19_000..21_000).contains(&dropped), "{dropped}");
    }
}
