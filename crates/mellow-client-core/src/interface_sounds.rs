//! The interface's own sounds (DESIGN.md 2.11): a soft click when a button is pressed, a pop
//! when a message leaves, a rise when a menu or dialog opens, and so on. They are Ogg Opus files
//! of `design/sounds/` (from "Cute & Cozy UI SFX Pack" by Case Portman Audio, trimmed and
//! levelled), embedded here for the native clients; the web client imports the same files.
//! On by default; Settings, Notifications, "Interface sounds" turns them off.

/// What the interface answers with a sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InterfaceSound {
    /// A button, a row or an icon pressed.
    Press,
    /// A switch turned on.
    SwitchOn,
    /// A switch turned off.
    SwitchOff,
    /// A menu, popover or dialog opens.
    Open,
    /// A menu, popover or dialog closes.
    Close,
    /// Your message leaves.
    Send,
    /// You add a reaction.
    React,
    /// A channel, conversation or server opened.
    Navigate,
    /// Something you asked for failed.
    Error,
    /// Your screen share started.
    ShareStart,
    /// Your screen share stopped.
    ShareStop,
}

impl InterfaceSound {
    pub const ALL: [Self; 11] = [
        Self::Press,
        Self::SwitchOn,
        Self::SwitchOff,
        Self::Open,
        Self::Close,
        Self::Send,
        Self::React,
        Self::Navigate,
        Self::Error,
        Self::ShareStart,
        Self::ShareStop,
    ];

    /// The sound's files in `design/sounds/`: several for a sound heard often, so a run of
    /// presses never repeats one sample.
    #[must_use]
    pub const fn variants(self) -> &'static [(&'static str, &'static [u8])] {
        macro_rules! sound {
            ($name:literal) => {
                (
                    $name,
                    include_bytes!(concat!("../../../design/sounds/", $name)) as &[u8],
                )
            };
        }
        match self {
            Self::Press => &[sound!("ui-press-1.opus"), sound!("ui-press-2.opus")],
            Self::SwitchOn => &[sound!("ui-switch-on.opus")],
            Self::SwitchOff => &[sound!("ui-switch-off.opus")],
            Self::Open => &[sound!("ui-open.opus")],
            Self::Close => &[sound!("ui-close.opus")],
            Self::Send => &[sound!("ui-send.opus")],
            Self::React => &[sound!("ui-react.opus")],
            Self::Navigate => &[sound!("ui-navigate.opus")],
            Self::Error => &[sound!("ui-error.opus")],
            Self::ShareStart => &[sound!("ui-share-start.opus")],
            Self::ShareStop => &[sound!("ui-share-stop.opus")],
        }
    }

    /// The shortest time between two plays of this sound: a burst of presses (a key held on a
    /// list, double clicks) stays one sound, not a buzz.
    #[must_use]
    pub const fn shortest_repeat_milliseconds(self) -> u64 {
        match self {
            Self::Press | Self::Navigate | Self::React => 60,
            Self::SwitchOn | Self::SwitchOff | Self::Open | Self::Close | Self::Send => 90,
            Self::Error | Self::ShareStart | Self::ShareStop => 250,
        }
    }
}

/// How far each play's pitch moves at most, as a fraction: the same click twice never sounds
/// mechanical (`game-juice`: ±3 to 6 %).
pub const PITCH_VARIATION: f32 = 0.04;

/// The playback rate of play number `count` of a sound: a fixed, varied sequence within
/// `PITCH_VARIATION` around 1, so tests and both clients hear the same thing.
#[must_use]
pub fn pitch_of_play(count: u32) -> f32 {
    // Steps of a golden-ratio walk over [-1, 1): spread out, never the same twice in a row.
    let position = (f64::from(count) * 0.618_033_988_75).fract() * 2.0 - 1.0;
    #[allow(clippy::cast_possible_truncation)]
    let position = position as f32;
    1.0 + position * PITCH_VARIATION
}

/// Which variant play number `count` uses: they take turns.
#[must_use]
pub fn variant_of_play(sound: InterfaceSound, count: u32) -> usize {
    let variants = sound.variants().len().max(1);
    usize::try_from(count).unwrap_or(0) % variants
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_interface_sound_is_an_embedded_ogg_file() {
        for sound in InterfaceSound::ALL {
            assert!(!sound.variants().is_empty(), "{sound:?}");
            for (name, bytes) in sound.variants() {
                assert!(bytes.starts_with(b"OggS"), "{name}");
                assert!(bytes.len() < 8_192, "{name} stays small");
            }
        }
    }

    #[test]
    fn plays_vary_in_pitch_within_bounds_and_never_repeat_back_to_back() {
        let pitches: Vec<f32> = (0..200).map(pitch_of_play).collect();
        for pair in pitches.windows(2) {
            assert!((pair[0] - pair[1]).abs() > 0.001);
        }
        for pitch in pitches {
            assert!((1.0 - PITCH_VARIATION..=1.0 + PITCH_VARIATION).contains(&pitch));
        }
    }

    #[test]
    fn a_sound_with_two_files_alternates_them() {
        assert_eq!(variant_of_play(InterfaceSound::Press, 0), 0);
        assert_eq!(variant_of_play(InterfaceSound::Press, 1), 1);
        assert_eq!(variant_of_play(InterfaceSound::Press, 2), 0);
        assert_eq!(variant_of_play(InterfaceSound::Send, 7), 0);
    }
}
