//! `voice-bench-dfn <attenuation limit dB> <input.f32> <output.f32> [<input> <output>...]`:
//! DeepFilterNet 3 over 48 kHz mono raw `f32` files, one 10 ms hop at a time, with the model's
//! delay removed from the output; prints one JSON line per file with the time per hop.

use std::time::Instant;

use df::tract::{DfParams, DfTract, RuntimeParams};
use ndarray::{Array2, ArrayView2};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let attenuation_limit: f32 = arguments.first().ok_or("no attenuation limit")?.parse()?;
    for pair in arguments[1..].chunks_exact(2) {
        let bytes = std::fs::read(&pair[0])?;
        let samples: Vec<f32> = bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let started = Instant::now();
        let params = RuntimeParams::default_with_ch(1).with_atten_lim(attenuation_limit);
        let mut model = DfTract::new(DfParams::default(), &params)?;
        let load_seconds = started.elapsed().as_secs_f64();
        let hop = model.hop_size;
        let delay = model.fft_size - model.hop_size + model.lookahead * model.hop_size;
        // Padded so the delayed tail comes out too.
        let mut padded = samples.clone();
        padded.resize(samples.len() + delay + hop, 0.0);
        let mut enhanced = vec![0.0_f32; padded.len()];
        let mut hop_nanoseconds = Vec::new();
        for (input, output) in padded.chunks_exact(hop).zip(enhanced.chunks_exact_mut(hop)) {
            let noisy = ArrayView2::from_shape((1, hop), input)?;
            let mut out = Array2::<f32>::zeros((1, hop));
            let start = Instant::now();
            model.process(noisy, out.view_mut())?;
            hop_nanoseconds.push(start.elapsed().as_nanos());
            output.copy_from_slice(out.as_slice().ok_or("not contiguous")?);
        }
        let aligned = &enhanced[delay..delay + samples.len()];
        let out: Vec<u8> = aligned.iter().flat_map(|s| s.to_le_bytes()).collect();
        std::fs::write(&pair[1], out)?;
        hop_nanoseconds.sort_unstable();
        let median = hop_nanoseconds[hop_nanoseconds.len() / 2];
        let p99 = hop_nanoseconds[hop_nanoseconds.len() * 99 / 100];
        let mean = hop_nanoseconds.iter().sum::<u128>() / hop_nanoseconds.len() as u128;
        println!(
            "{{\"file\": {:?}, \"hop\": {hop}, \"delay_samples\": {delay}, \"load_s\": {load_seconds:.3}, \"median_ns\": {median}, \"p99_ns\": {p99}, \"mean_ns\": {mean}}}",
            pair[0]
        );
    }
    Ok(())
}
