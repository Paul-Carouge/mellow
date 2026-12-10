//! The offline video bench (`tools/perf/media/README.md`): reproducible screen and camera
//! sequences through the desktop's own conversions and simulcast VP8 encoder and decoder
//! (`mellow_media::video_lab`), with the time, the bytes and the quality of each layer; and a
//! scorer for pictures another encoder decoded, so other codecs are compared on the same pictures.
//!
//! ```text
//! cargo run -p mellow-media --release --features video-lab --example video_codec_bench -- \
//!     vp8 --scene screen-text-scroll --size 2560x1440 --kind screen-1440 --frames 150
//! video_codec_bench generate --scene screen-text-scroll --size 1920x1080 --frames 150 > in.y4m
//! video_codec_bench score --scene screen-text-scroll --size 1920x1080 --frames 150 --distorted out.y4m
//! ```
//!
//! Scenes are generated in BGRA, as a screen capture hands them over, and converted by the
//! engine; `--y4m <file>` reads a real sequence instead (`--y4m-step 2` keeps every second
//! picture of a 60 fps file). Results are JSON on standard output.

// A command-line tool: it prints its results and errors on the terminal.
#![allow(clippy::print_stdout, clippy::print_stderr)]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "pixel arithmetic and statistics on small, bounded values"
)]

use std::error::Error;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::time::{Duration, Instant};

use mellow_media::video_lab::{
    LabEncodedFrame, LabPicture, LabSimulcastEncoder, LabVp8Decoder, layer_bits_per_second,
    layer_picture_size, process_cpu_time,
};
use mellow_media::{CapturedPixelFormat, ScreenShareQuality, VideoSourceKind};
use mellow_protocol::SimulcastLayer;
use serde_json::{Value, json};
use ssimulacra2::{ColorPrimaries, Rgb, TransferCharacteristic, compute_frame_ssimulacra2};

type BenchResult<T> = Result<T, Box<dyn Error>>;

/// The engine encodes at 30 pictures a second (`simulcast::FRAMES_PER_SECOND`).
const FRAMES_PER_SECOND: u64 = 30;
const RTP_TICKS_PER_FRAME: u64 = 90_000 / FRAMES_PER_SECOND;
/// The receiver's libvpx threads (`video_receiver::DECODER_THREADS`).
const DECODER_THREADS: u32 = 2;
const LAYERS: [SimulcastLayer; 3] = [
    SimulcastLayer::Quarter,
    SimulcastLayer::Low,
    SimulcastLayer::High,
];

fn main() -> std::process::ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("video_codec_bench: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

struct Options {
    scene: String,
    size: (u32, u32),
    frames: usize,
    kind: VideoSourceKind,
    y4m: Option<String>,
    y4m_step: usize,
    distorted: Option<String>,
    ssimulacra2_every: usize,
    /// Pictures left out of the quality figures: the first keyframe and the rate control's
    /// start weigh heavily on a few seconds; `--warmup 60` scores the steady state.
    warmup: usize,
    layers: Vec<SimulcastLayer>,
}

fn option<'a>(arguments: &'a [String], name: &str) -> Option<&'a str> {
    arguments
        .iter()
        .position(|argument| argument == name)
        .and_then(|index| arguments.get(index + 1))
        .map(String::as_str)
}

fn parse_size(text: &str) -> BenchResult<(u32, u32)> {
    let (width, height) = text.split_once('x').ok_or("size is WIDTHxHEIGHT")?;
    Ok((width.parse()?, height.parse()?))
}

fn parse_kind(text: &str) -> BenchResult<VideoSourceKind> {
    Ok(match text {
        "camera" => VideoSourceKind::Camera,
        "screen-720" => VideoSourceKind::Screen(ScreenShareQuality::Standard),
        "screen-1080" => VideoSourceKind::Screen(ScreenShareQuality::High),
        "screen-1440" => VideoSourceKind::Screen(ScreenShareQuality::Highest),
        _ => return Err(format!("unknown kind {text}").into()),
    })
}

fn parse_layer(text: &str) -> BenchResult<SimulcastLayer> {
    Ok(match text {
        "q" => SimulcastLayer::Quarter,
        "l" => SimulcastLayer::Low,
        "h" => SimulcastLayer::High,
        _ => return Err(format!("unknown layer {text}").into()),
    })
}

fn parse_options(arguments: &[String]) -> BenchResult<Options> {
    let layers = match option(arguments, "--layers") {
        Some(list) => list
            .split(',')
            .map(parse_layer)
            .collect::<BenchResult<_>>()?,
        None => LAYERS.to_vec(),
    };
    Ok(Options {
        scene: option(arguments, "--scene")
            .unwrap_or("screen-text-scroll")
            .to_owned(),
        size: parse_size(option(arguments, "--size").unwrap_or("1920x1080"))?,
        frames: option(arguments, "--frames").unwrap_or("150").parse()?,
        kind: parse_kind(option(arguments, "--kind").unwrap_or("screen-1080"))?,
        y4m: option(arguments, "--y4m").map(str::to_owned),
        y4m_step: option(arguments, "--y4m-step").unwrap_or("1").parse()?,
        distorted: option(arguments, "--distorted").map(str::to_owned),
        ssimulacra2_every: option(arguments, "--ssimulacra2-every")
            .unwrap_or("15")
            .parse()?,
        warmup: option(arguments, "--warmup").unwrap_or("0").parse()?,
        layers,
    })
}

fn run(arguments: &[String]) -> BenchResult<()> {
    let (command, rest) = arguments
        .split_first()
        .ok_or("usage: video_codec_bench vp8|generate|score [options]")?;
    let options = parse_options(rest)?;
    match command.as_str() {
        "vp8" => run_vp8(&options),
        "generate" => generate(&options),
        "score" => score(&options),
        _ => Err(format!("unknown command {command}").into()),
    }
}

// ---------------------------------------------------------------------------------------------
// Sources

/// A deterministic generator: the same seed gives the same pictures on every machine.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound.max(1)
    }
}

/// Noise that depends only on its inputs (film grain, sensor noise).
fn hash_noise(x: u32, y: u32, t: u32) -> i32 {
    let mut value = u64::from(x).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ u64::from(y).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ u64::from(t).wrapping_mul(0x1656_67B1_9E37_79F9);
    value ^= value >> 29;
    value = value.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value ^= value >> 32;
    (value % 17) as i32 - 8
}

#[derive(Clone, Copy)]
struct Theme {
    background: [u8; 3],
    text: [[u8; 3]; 3],
}

/// A light document page, black text.
const LIGHT_PAGE: Theme = Theme {
    background: [250, 250, 250],
    text: [[20, 20, 20], [40, 40, 40], [30, 30, 140]],
};
/// A dark code editor: syntax colours over a dark background (BGR order below is applied as RGB).
const DARK_EDITOR: Theme = Theme {
    background: [35, 27, 34],
    text: [[220, 220, 220], [120, 200, 250], [240, 170, 110]],
};

/// Glyph cells, in pixels, whatever the screen size: text keeps its size on larger screens.
const CELL_WIDTH: usize = 9;
const CELL_HEIGHT: usize = 18;

/// A page of pseudo-text in BGRA: words of 5 × 7 glyphs drawn with 1-pixel strokes, the fine,
/// high-contrast detail that makes text hard to encode.
fn text_canvas(width: usize, height: usize, theme: Theme, seed: u64) -> Vec<u8> {
    let mut canvas = Vec::with_capacity(width * height * 4);
    for _ in 0..width * height {
        let [red, green, blue] = theme.background;
        canvas.extend_from_slice(&[blue, green, red, 255]);
    }
    let mut random = Random(seed | 1);
    let glyphs: Vec<u64> = (0..64).map(|_| random.next() & 0x7_FFFF_FFFF).collect();
    let columns = width / CELL_WIDTH;
    for line in 0..height / CELL_HEIGHT {
        if random.below(9) == 0 {
            continue; // a blank line between paragraphs
        }
        let indent = random.below(6) as usize * 2;
        let length = columns.saturating_sub(indent + random.below(columns as u64 / 3) as usize);
        let color = theme.text[random.below(3) as usize];
        let mut column = indent;
        while column < length {
            let word = 2 + random.below(8) as usize;
            for _ in 0..word.min(length - column) {
                let glyph = glyphs[random.below(64) as usize];
                draw_glyph(&mut canvas, width, (column, line), glyph, color);
                column += 1;
            }
            column += 1;
        }
    }
    canvas
}

fn draw_glyph(
    canvas: &mut [u8],
    width: usize,
    (column, line): (usize, usize),
    glyph: u64,
    [red, green, blue]: [u8; 3],
) {
    for row in 0..7 {
        for bit in 0..5 {
            if glyph >> (row * 5 + bit) & 1 == 0 {
                continue;
            }
            // Each glyph bit is one pixel wide and two tall, from the cell's corner (2, 3).
            for dy in 0..2 {
                let x = column * CELL_WIDTH + 2 + bit;
                let y = line * CELL_HEIGHT + 3 + row * 2 + dy;
                let at = (y * width + x) * 4;
                if let Some(pixel) = canvas.get_mut(at..at + 4) {
                    pixel.copy_from_slice(&[blue, green, red, 255]);
                }
            }
        }
    }
}

/// A 12 × 19 arrow pointer, white with a black edge, its tip at `(x, y)`.
fn draw_pointer(frame: &mut [u8], (width, height): (usize, usize), (x, y): (usize, usize)) {
    for dy in 0..19_usize {
        for dx in 0..=dy.min(12) {
            let (px, py) = (x + dx, y + dy);
            if px >= width || py >= height {
                continue;
            }
            let is_edge = dx == 0 || dx == dy.min(12) || dy == 18;
            let value = if is_edge { 0 } else { 255 };
            let at = (py * width + px) * 4;
            frame[at..at + 4].copy_from_slice(&[value, value, value, 255]);
        }
    }
}

/// Natural-looking motion: drifting colour fields, moving textured shapes and grain.
fn natural_pixel(x: u32, y: u32, t: u32, scale: f32) -> [u8; 3] {
    let (xf, yf, tf) = (x as f32 / scale, y as f32 / scale, t as f32);
    let field = |phase: f32| {
        (xf * 0.011 + tf * 0.031 + phase).sin() * (yf * 0.009 - tf * 0.017 + phase * 2.0).cos()
    };
    let mut channels = [
        110.0 + 70.0 * field(0.0),
        100.0 + 60.0 * field(1.3),
        90.0 + 60.0 * field(2.6),
    ];
    // A head-sized ellipse swaying, with skin-like texture.
    let (center_x, center_y) = (
        640.0 + 120.0 * (tf * 0.05).sin(),
        380.0 + 25.0 * (tf * 0.08).cos(),
    );
    let (dx, dy) = ((xf - center_x) / 170.0, (yf - center_y) / 220.0);
    if dx * dx + dy * dy < 1.0 {
        let texture = 12.0 * ((xf - center_x) * 0.21).sin() * ((yf - center_y) * 0.17).cos();
        channels = [200.0 + texture, 160.0 + texture, 135.0 + texture];
    }
    let grain = hash_noise(x, y, t) as f32 * 0.5;
    channels.map(|value| (value + grain).clamp(0.0, 255.0) as u8)
}

fn fill_natural(
    frame: &mut [u8],
    width: usize,
    (left, top, region_width, region_height): (usize, usize, usize, usize),
    t: u32,
    scale: f32,
) {
    for y in 0..region_height {
        for x in 0..region_width {
            let [red, green, blue] = natural_pixel(x as u32, y as u32, t, scale);
            let at = ((top + y) * width + left + x) * 4;
            frame[at..at + 4].copy_from_slice(&[blue, green, red, 255]);
        }
    }
}

/// The pictures of one run, in the engine's I420 after its own conversion.
struct Source {
    scene: String,
    size: (usize, usize),
    canvas: Vec<u8>,
    y4m: Option<Y4mReader>,
    y4m_step: usize,
}

impl Source {
    fn new(options: &Options) -> BenchResult<Self> {
        let (width, height) = (options.size.0 as usize, options.size.1 as usize);
        if let Some(path) = &options.y4m {
            let reader = Y4mReader::open(path)?;
            let size = (reader.width, reader.height);
            return Ok(Self {
                scene: format!("y4m:{path}"),
                size,
                canvas: Vec::new(),
                y4m: Some(reader),
                y4m_step: options.y4m_step.max(1),
            });
        }
        let canvas = match options.scene.as_str() {
            "screen-text-scroll" => text_canvas(width, height * 4, LIGHT_PAGE, 7),
            "screen-static-cursor" | "screen-video-window" => {
                text_canvas(width, height, DARK_EDITOR, 11)
            }
            "camera-synthetic" => Vec::new(),
            scene => return Err(format!("unknown scene {scene}").into()),
        };
        Ok(Self {
            scene: options.scene.clone(),
            size: (width, height),
            canvas,
            y4m: None,
            y4m_step: 1,
        })
    }

    /// Picture `index` as capture hands it over: BGRA for generated scenes, I420 for a file.
    fn capture(&mut self, index: usize) -> BenchResult<(CapturedPixelFormat, Vec<u8>)> {
        let (width, height) = self.size;
        if let Some(reader) = &mut self.y4m {
            for _ in 1..self.y4m_step {
                reader.next_frame()?;
            }
            return Ok((CapturedPixelFormat::I420, reader.next_frame()?));
        }
        let t = index as u32;
        let mut frame = vec![0; width * height * 4];
        match self.scene.as_str() {
            "screen-text-scroll" => {
                // 6 pixels a picture (180 a second), wrapping over a page four screens tall.
                let offset = (index * 6) % (height * 3);
                frame.copy_from_slice(
                    &self.canvas[offset * width * 4..(offset + height) * width * 4],
                );
            }
            "screen-static-cursor" => {
                frame.copy_from_slice(&self.canvas);
                // Typing: a caret and one more glyph every third picture on one line.
                let typed = index / 3;
                for column in 0..typed.min(width / CELL_WIDTH - 1) {
                    draw_glyph(
                        &mut frame,
                        width,
                        (column, 3),
                        0x5_5AA5_5AA5 ^ (column as u64 * 0x9_E377),
                        [255, 255, 255],
                    );
                }
                let angle = t as f32 * 0.07;
                let pointer = (
                    (width as f32 * (0.5 + 0.35 * angle.cos())) as usize,
                    (height as f32 * (0.5 + 0.35 * (angle * 1.3).sin())) as usize,
                );
                draw_pointer(&mut frame, (width, height), pointer);
            }
            "screen-video-window" => {
                frame.copy_from_slice(&self.canvas);
                // A 16:9 player over two fifths of the screen's width, as a video in a browser.
                let region_width = (width * 2 / 5) & !1;
                let region_height = (region_width * 9 / 16) & !1;
                let scale = region_width as f32 / 1_280.0;
                fill_natural(
                    &mut frame,
                    width,
                    (width / 2, height / 5, region_width, region_height),
                    t,
                    scale,
                );
            }
            _ => {
                let scale = width as f32 / 1_280.0;
                fill_natural(&mut frame, width, (0, 0, width, height), t, scale);
            }
        }
        Ok((CapturedPixelFormat::Bgra, frame))
    }
}

struct Y4mReader {
    reader: BufReader<Box<dyn Read>>,
    width: usize,
    height: usize,
}

impl Y4mReader {
    fn open(path: &str) -> BenchResult<Self> {
        let input: Box<dyn Read> = if path == "-" {
            Box::new(std::io::stdin())
        } else {
            Box::new(File::open(path)?)
        };
        let mut reader = BufReader::with_capacity(1 << 22, input);
        let mut header = String::new();
        reader.read_line(&mut header)?;
        if !header.starts_with("YUV4MPEG2") {
            return Err("not a y4m stream".into());
        }
        let field = |tag: char| -> BenchResult<usize> {
            header
                .split_whitespace()
                .find_map(|token| token.strip_prefix(tag))
                .ok_or_else(|| format!("y4m header without {tag}").into())
                .and_then(|value| value.parse().map_err(Into::into))
        };
        let colour = header
            .split_whitespace()
            .find_map(|token| token.strip_prefix('C'))
            .unwrap_or("420");
        if !colour.starts_with("420") {
            return Err(format!("y4m colour space {colour} is not 8-bit 4:2:0").into());
        }
        Ok(Self {
            width: field('W')?,
            height: field('H')?,
            reader,
        })
    }

    fn next_frame(&mut self) -> BenchResult<Vec<u8>> {
        let mut marker = String::new();
        if self.reader.read_line(&mut marker)? == 0 {
            return Err("y4m stream ended".into());
        }
        let chroma = self.width.div_ceil(2) * self.height.div_ceil(2);
        let mut bytes = vec![0; self.width * self.height + 2 * chroma];
        self.reader.read_exact(&mut bytes)?;
        Ok(bytes)
    }
}

// ---------------------------------------------------------------------------------------------
// Measures

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn percentile(values: &[f64], fraction: f64) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[((sorted.len() - 1) as f64 * fraction).round() as usize]
}

fn summary(values: &[f64]) -> Value {
    json!({
        "p50": percentile(values, 0.5),
        "p95": percentile(values, 0.95),
        "max": percentile(values, 1.0),
        "mean": values.iter().sum::<f64>() / values.len().max(1) as f64,
    })
}

/// Luma PSNR of `distorted` against `reference`, capped at 100 dB for identical pictures.
fn luma_psnr(reference: &LabPicture, distorted: &LabPicture) -> f64 {
    let (reference_luma, ..) = reference.planes();
    let (distorted_luma, ..) = distorted.planes();
    let squared_error: u64 = reference_luma
        .iter()
        .zip(distorted_luma)
        .map(|(a, b)| {
            let difference = i64::from(*a) - i64::from(*b);
            (difference * difference) as u64
        })
        .sum();
    if squared_error == 0 {
        return 100.0;
    }
    let mean = squared_error as f64 / reference_luma.len() as f64;
    10.0 * (255.0 * 255.0 / mean).log10()
}

/// SSIMULACRA2 of the two pictures as the interface shows them (the engine's BGRA conversion).
fn ssimulacra2_score(reference: &LabPicture, distorted: &LabPicture) -> BenchResult<f64> {
    let as_rgb = |picture: &LabPicture| -> BenchResult<Rgb> {
        let bgra = picture.to_bgra().ok_or("BGRA conversion failed")?;
        let pixels = bgra
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| {
                [
                    f32::from(pixel[2]) / 255.0,
                    f32::from(pixel[1]) / 255.0,
                    f32::from(pixel[0]) / 255.0,
                ]
            })
            .collect();
        Ok(Rgb::new(
            pixels,
            picture.width() as usize,
            picture.height() as usize,
            TransferCharacteristic::SRGB,
            ColorPrimaries::BT709,
        )?)
    };
    Ok(compute_frame_ssimulacra2(
        as_rgb(reference)?,
        as_rgb(distorted)?,
    )?)
}

/// What one layer did over the run.
#[derive(Default)]
struct LayerRecord {
    bytes_per_frame: Vec<usize>,
    keyframes: Vec<(usize, usize)>,
    dropped: usize,
    decode_milliseconds: Vec<f64>,
    psnr: Vec<f64>,
    ssimulacra2: Vec<f64>,
    last_decoded: Option<LabPicture>,
}

impl LayerRecord {
    /// Counts one picture of this layer: its frame decoded and timed, or a dropped frame.
    fn add_frame(
        &mut self,
        index: usize,
        frame: Option<&LabEncodedFrame>,
        decoder: &mut LabVp8Decoder,
    ) -> BenchResult<()> {
        let Some(frame) = frame else {
            self.bytes_per_frame.push(0);
            self.dropped += 1;
            return Ok(());
        };
        self.bytes_per_frame.push(frame.bytes.len());
        if frame.is_keyframe {
            self.keyframes.push((index, frame.bytes.len()));
        }
        let started = Instant::now();
        let timed_picture =
            decoder.decode(&frame.bytes, |view| (started.elapsed(), view.to_picture()))?;
        if let Some((elapsed, picture)) = timed_picture {
            self.decode_milliseconds.push(milliseconds(elapsed));
            self.last_decoded = Some(picture);
        }
        Ok(())
    }

    fn report(&self, layer: SimulcastLayer, kind: VideoSourceKind, size: (u32, u32)) -> Value {
        let frames = self.bytes_per_frame.len().max(1);
        let total: usize = self.bytes_per_frame.iter().sum();
        let window = FRAMES_PER_SECOND as usize;
        let worst_second = self
            .bytes_per_frame
            .windows(window.min(frames))
            .map(|second| second.iter().sum::<usize>())
            .max()
            .unwrap_or(total);
        let bits_per_frame = |bytes: usize| bytes as f64 * 8.0;
        json!({
            "layer": format!("{layer:?}"),
            "size": format!("{}x{}", size.0, size.1),
            "asked_kbps": layer_bits_per_second(kind, layer) / 1_000,
            "mean_kbps": bits_per_frame(total) * FRAMES_PER_SECOND as f64 / frames as f64 / 1_000.0,
            "worst_second_kb": worst_second as f64 / 1_000.0,
            "keyframes": self.keyframes.iter().map(|(at, bytes)| json!({"frame": at, "bytes": bytes})).collect::<Vec<_>>(),
            "dropped_frames": self.dropped,
            "decode_ms": summary(&self.decode_milliseconds),
            "psnr_y_db": summary(&self.psnr),
            "ssimulacra2": summary(&self.ssimulacra2),
        })
    }
}

/// Each layer's reference: the engine's own shrunk pictures, each from the one above.
fn layer_references(
    kind: VideoSourceKind,
    source_size: (u32, u32),
    picture: LabPicture,
) -> Vec<(SimulcastLayer, LabPicture)> {
    let mut above = picture;
    let mut references = Vec::new();
    for layer in LAYERS.iter().rev() {
        let size = layer_picture_size(kind, source_size, *layer);
        if (above.width(), above.height()) != size {
            above = above.scaled(size.0, size.1);
        }
        references.push((*layer, above.clone()));
    }
    references
}

fn run_vp8(options: &Options) -> BenchResult<()> {
    let mut source = Source::new(options)?;
    let kind = options.kind;
    let source_size = (source.size.0 as u32, source.size.1 as u32);
    let mut encoder = LabSimulcastEncoder::new(kind);
    encoder.set_active_layers(&options.layers);
    let mut decoders = LAYERS
        .iter()
        .map(|_| LabVp8Decoder::new(DECODER_THREADS))
        .collect::<Result<Vec<_>, _>>()?;
    let mut records: Vec<LayerRecord> = LAYERS.iter().map(|_| LayerRecord::default()).collect();
    let (mut conversion, mut nv12_conversion, mut display_conversion) =
        (Vec::new(), Vec::new(), Vec::new());
    let (mut encode_wall, mut encode_cpu) = (Vec::new(), Duration::ZERO);
    let has_cpu_time = process_cpu_time().is_some();
    for index in 0..options.frames {
        let (format, bytes) = source.capture(index)?;
        let nv12_check = format == CapturedPixelFormat::Bgra && index % 5 == 0;
        let started = Instant::now();
        let picture = LabPicture::from_capture(source_size.0, source_size.1, format, bytes)?;
        if format == CapturedPixelFormat::Bgra {
            conversion.push(milliseconds(started.elapsed()));
        }
        if nv12_check {
            let nv12 = picture.to_nv12();
            let started = Instant::now();
            let from_nv12 = LabPicture::from_capture(
                source_size.0,
                source_size.1,
                CapturedPixelFormat::Nv12,
                nv12,
            )?;
            nv12_conversion.push(milliseconds(started.elapsed()));
            drop(from_nv12);
        }
        if index == options.frames / 2 {
            encoder.request_keyframe(None); // a watcher joining mid-run
        }
        let cpu_before = process_cpu_time();
        let started = Instant::now();
        let frames = encoder.encode(&picture, index as u64 * RTP_TICKS_PER_FRAME)?;
        encode_wall.push(milliseconds(started.elapsed()));
        if let (Some(before), Some(after)) = (cpu_before, process_cpu_time()) {
            encode_cpu += after.saturating_sub(before);
        }
        let references = layer_references(kind, source_size, picture);
        let is_sampled = index % options.ssimulacra2_every.max(1) == 0;
        for (slot, layer) in LAYERS.iter().enumerate() {
            if !options.layers.contains(layer) {
                continue;
            }
            let record = &mut records[slot];
            let reference = &references
                .iter()
                .find(|(candidate, _)| candidate == layer)
                .ok_or("no reference for layer")?
                .1;
            let frame = frames.iter().find(|frame| frame.layer == *layer);
            record.add_frame(index, frame, &mut decoders[slot])?;
            // What a watcher sees now: the newest decoded picture, maybe an older one.
            if let Some(shown) = &record.last_decoded
                && index >= options.warmup
            {
                record.psnr.push(luma_psnr(reference, shown));
                if is_sampled {
                    record
                        .ssimulacra2
                        .push(ssimulacra2_score(reference, shown)?);
                }
                if *layer == SimulcastLayer::High {
                    let started = Instant::now();
                    let bgra = shown.to_bgra();
                    display_conversion.push(milliseconds(started.elapsed()));
                    drop(bgra);
                }
            }
        }
    }
    let encoded_frames = encode_wall.len().max(1) as f64;
    let layers: Vec<Value> = LAYERS
        .iter()
        .zip(&records)
        .filter(|(layer, _)| options.layers.contains(layer))
        .map(|(layer, record)| {
            record.report(*layer, kind, layer_picture_size(kind, source_size, *layer))
        })
        .collect();
    let report = json!({
        "codec": "vp8 (engine: mellow-media simulcast, libvpx 1.17.0)",
        "scene": source.scene,
        "source_size": format!("{}x{}", source_size.0, source_size.1),
        "kind": format!("{kind:?}"),
        "frames": options.frames,
        "encode_wall_ms": summary(&encode_wall),
        "encode_cpu_ms_per_frame": has_cpu_time.then(|| milliseconds(encode_cpu) / encoded_frames),
        "bgra_to_i420_ms": summary(&conversion),
        "nv12_to_i420_ms": summary(&nv12_conversion),
        "top_i420_to_bgra_ms": summary(&display_conversion),
        "layers": layers,
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

/// Writes the engine-converted pictures as y4m on standard output, for other encoders.
fn generate(options: &Options) -> BenchResult<()> {
    let mut source = Source::new(options)?;
    let (width, height) = (source.size.0 as u32, source.size.1 as u32);
    let mut output = BufWriter::with_capacity(1 << 22, std::io::stdout().lock());
    writeln!(
        output,
        "YUV4MPEG2 W{width} H{height} F30:1 Ip A1:1 C420jpeg"
    )?;
    for index in 0..options.frames {
        let (format, bytes) = source.capture(index)?;
        let picture = LabPicture::from_capture(width, height, format, bytes)?;
        let (luma, blue, red) = picture.planes();
        output.write_all(b"FRAME\n")?;
        output.write_all(luma)?;
        output.write_all(blue)?;
        output.write_all(red)?;
    }
    output.flush()?;
    Ok(())
}

/// Scores a decoded y4m (`--distorted`, `-` for standard input) against the same source.
fn score(options: &Options) -> BenchResult<()> {
    let mut source = Source::new(options)?;
    let (width, height) = (source.size.0 as u32, source.size.1 as u32);
    let mut distorted = Y4mReader::open(options.distorted.as_deref().ok_or("--distorted")?)?;
    if (distorted.width, distorted.height) != source.size {
        return Err("the distorted pictures are not the source's size".into());
    }
    let (mut psnr, mut ssimulacra2) = (Vec::new(), Vec::new());
    for index in 0..options.frames {
        let (format, bytes) = source.capture(index)?;
        let reference = LabPicture::from_capture(width, height, format, bytes)?;
        let Ok(decoded) = distorted.next_frame() else {
            break;
        };
        if index < options.warmup {
            continue;
        }
        let decoded = LabPicture::from_capture(width, height, CapturedPixelFormat::I420, decoded)?;
        psnr.push(luma_psnr(&reference, &decoded));
        if index % options.ssimulacra2_every.max(1) == 0 {
            ssimulacra2.push(ssimulacra2_score(&reference, &decoded)?);
        }
    }
    let report = json!({
        "scene": source.scene,
        "frames_scored": psnr.len(),
        "psnr_y_db": summary(&psnr),
        "ssimulacra2": summary(&ssimulacra2),
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
