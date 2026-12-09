//! The interface's own sounds (DESIGN.md 2.11, `mellow_client_core::interface_sounds`): decoded
//! on first use, varied in pitch, kept from buzzing, and played through the call when there is
//! one (so the echo canceller hears them), else on the chosen output.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, Global};
use mellow_client_core::interface_sounds::{
    DEFAULT_INTERFACE_SOUND_VOLUME_PERCENT, InterfaceSound, InterfaceSoundGroup,
    interface_sound_gain, pitch_of_play, variant_of_play,
};
use mellow_media::{LocalSound, decode_sound_source};

use crate::preferences::preferences;
use crate::voice::voice;

/// What has been decoded and when each sound last played.
#[derive(Default)]
struct InterfaceSounds {
    decoded: HashMap<(InterfaceSound, usize), Option<Arc<[f32]>>>,
    plays: HashMap<InterfaceSound, Played>,
}

impl Global for InterfaceSounds {}

#[derive(Clone, Copy)]
struct Played {
    count: u32,
    at: Instant,
}

/// Plays `sound` unless the person turned interface sounds off or it just played. Safe to call
/// from inside any entity's update, the voice's included: the voice is reached after it.
pub fn play_interface_sound(sound: InterfaceSound, cx: &mut App) {
    if !is_interface_sound_on(sound, cx) {
        return;
    }
    // No app voice: a test of another view, which plays nothing.
    let Some(voice) = voice(cx) else {
        return;
    };
    let gain = chosen_gain(cx);
    let now = Instant::now();
    let sounds = cx.default_global::<InterfaceSounds>();
    let last = sounds.plays.get(&sound).copied();
    if !is_past_the_shortest_repeat(sound, last.map(|played| played.at), now) {
        return;
    }
    let count = last.map_or(0, |played| played.count.wrapping_add(1));
    sounds.plays.insert(sound, Played { count, at: now });
    let variant = variant_of_play(sound, count);
    // A file is a few kilobytes of Opus: decoding it takes well under a millisecond, once.
    let samples = sounds
        .decoded
        .entry((sound, variant))
        .or_insert_with(|| decoded(sound, variant))
        .clone();
    let Some(samples) = samples else {
        return;
    };
    let pitched: LocalSound = resampled(&samples, pitch_of_play(count), gain).into();
    // Deferred: a click handled inside the voice's own update would otherwise update it twice,
    // which GPUI refuses with a panic.
    cx.defer(move |cx| voice.update(cx, |voice, cx| voice.play_interface_sound(pitched, cx)));
}

/// What the samples are multiplied by at the volume chosen in Settings, Sounds.
fn chosen_gain(cx: &App) -> f32 {
    interface_sound_gain(
        preferences(cx).map_or(DEFAULT_INTERFACE_SOUND_VOLUME_PERCENT, |preferences| {
            preferences.interface_sound_volume_percent
        }),
    )
}

/// Whether `sound` may play: interface sounds on, and its group not turned off.
fn is_interface_sound_on(sound: InterfaceSound, cx: &App) -> bool {
    preferences(cx).is_some_and(|preferences| {
        !preferences.are_interface_sounds_off
            && !preferences
                .muted_interface_sound_groups
                .contains(&InterfaceSoundGroup::of(sound))
    })
}

/// Plays `sound` whatever the settings say: Settings, Sounds lets you hear a group before
/// choosing.
pub fn preview_interface_sound(sound: InterfaceSound, cx: &mut App) {
    let Some(voice) = voice(cx) else {
        return;
    };
    // At the chosen volume: the key lets you hear it too.
    let gain = chosen_gain(cx);
    let sounds = cx.default_global::<InterfaceSounds>();
    let samples = sounds
        .decoded
        .entry((sound, 0))
        .or_insert_with(|| decoded(sound, 0))
        .clone();
    if let Some(samples) = samples {
        let samples: LocalSound = resampled(&samples, 1.0, gain).into();
        cx.defer(move |cx| voice.update(cx, |voice, cx| voice.play_interface_sound(samples, cx)));
    }
}

fn is_past_the_shortest_repeat(sound: InterfaceSound, last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|last| {
        now.saturating_duration_since(last)
            >= Duration::from_millis(sound.shortest_repeat_milliseconds())
    })
}

fn decoded(sound: InterfaceSound, variant: usize) -> Option<Arc<[f32]>> {
    let (name, bytes) = sound.variants().get(variant)?;
    match decode_sound_source(Arc::from(*bytes)) {
        Ok(samples) if !samples.is_empty() => Some(samples.into()),
        Ok(_) => None,
        Err(error) => {
            tracing::warn!(%error, file = name, "cannot decode an interface sound");
            None
        }
    }
}

/// `samples` played `rate` times faster (higher and shorter above 1), by linear interpolation,
/// and `gain` times as loud: the variation is a few percent, far under what linear interpolation
/// smears audibly.
fn resampled(samples: &[f32], rate: f32, gain: f32) -> Vec<f32> {
    if samples.is_empty() || rate <= 0.0 {
        return Vec::new();
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let length = ((samples.len() as f32) / rate).floor() as usize;
    let last = samples.len() - 1;
    (0..length)
        .map(|index| {
            #[allow(clippy::cast_precision_loss)]
            let position = index as f32 * rate;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let before = (position.floor() as usize).min(last);
            let after = (before + 1).min(last);
            #[allow(clippy::cast_precision_loss)]
            let fraction = position - before as f32;
            (samples[before] + (samples[after] - samples[before]) * fraction) * gain
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rate_of_one_keeps_the_samples() {
        let samples = [0.0, 0.5, -0.5, 1.0];
        assert_eq!(resampled(&samples, 1.0, 1.0), samples);
    }

    #[test]
    fn the_gain_scales_every_sample() {
        let samples = [0.0, 0.5, -0.5, 1.0];
        assert_eq!(resampled(&samples, 1.0, 0.25), [0.0, 0.125, -0.125, 0.25]);
    }

    #[test]
    fn a_faster_rate_shortens_and_interpolates() {
        let samples = [0.0, 1.0, 2.0, 3.0, 4.0];
        let faster = resampled(&samples, 1.25, 1.0);
        assert_eq!(faster.len(), 4);
        assert!((faster[1] - 1.25).abs() < 1e-6);
        assert!((faster[3] - 3.75).abs() < 1e-6);
    }

    #[test]
    fn a_slower_rate_lengthens_without_reading_past_the_end() {
        let samples = [0.0, 1.0];
        let slower = resampled(&samples, 0.5, 1.0);
        assert_eq!(slower, [0.0, 0.5, 1.0, 1.0]);
    }

    #[test]
    fn a_sound_waits_its_shortest_repeat() {
        let start = Instant::now();
        let sound = InterfaceSound::Press;
        let repeat = Duration::from_millis(sound.shortest_repeat_milliseconds());
        assert!(is_past_the_shortest_repeat(sound, None, start));
        assert!(!is_past_the_shortest_repeat(
            sound,
            Some(start),
            start + repeat.saturating_sub(Duration::from_millis(1))
        ));
        assert!(is_past_the_shortest_repeat(
            sound,
            Some(start),
            start + repeat
        ));
    }

    #[test]
    fn every_interface_sound_decodes() {
        for sound in InterfaceSound::ALL {
            for variant in 0..sound.variants().len() {
                let samples = decoded(sound, variant).expect("decodes");
                // Short cues: under a second at 48 kHz.
                assert!(samples.len() < 48_000, "{sound:?} {variant}");
            }
        }
    }
}
