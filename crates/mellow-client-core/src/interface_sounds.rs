//! The interface's own sounds (DESIGN.md 2.11): a soft click when a button is pressed, a pop
//! when a message leaves, a rise when a menu or dialog opens, and so on. They are Ogg Opus files
//! of `design/sounds/` (from "Cute & Cozy UI SFX Pack" by Case Portman Audio and, for the keys,
//! "400 Sounds Pack", trimmed and levelled), embedded here for the native clients; the web client imports the same files.
//! On by default; Settings, Sounds turns them all off, or one [`InterfaceSoundGroup`] at a time.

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
    /// A file joins the message you are writing.
    Attach,
    /// A key typed in the message field.
    Type,
    /// Text deleted in the message field (Backspace, Delete, cut).
    Delete,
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
    pub const ALL: [Self; 14] = [
        Self::Press,
        Self::SwitchOn,
        Self::SwitchOff,
        Self::Open,
        Self::Close,
        Self::Send,
        Self::Attach,
        Self::Type,
        Self::Delete,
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
            Self::Attach => &[sound!("ui-attach.opus")],
            Self::Type => &[
                sound!("ui-type-1.opus"),
                sound!("ui-type-2.opus"),
                sound!("ui-type-3.opus"),
            ],
            Self::Delete => &[sound!("ui-delete.opus")],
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
            // Fast typing (about 12 keys a second) still ticks on most keys.
            Self::Type | Self::Delete => 35,
            Self::Press | Self::Navigate | Self::React => 60,
            Self::SwitchOn
            | Self::SwitchOff
            | Self::Open
            | Self::Close
            | Self::Send
            | Self::Attach => 90,
            Self::Error | Self::ShareStart | Self::ShareStop => 250,
        }
    }
}

/// A row of Settings, Sounds: the sounds a person turns off together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InterfaceSoundGroup {
    Clicks,
    Switches,
    Menus,
    Send,
    Attach,
    Typing,
    Reactions,
    Navigation,
    Errors,
    ScreenShare,
}

impl InterfaceSoundGroup {
    /// In the settings' order: the most frequent first.
    pub const ALL: [Self; 10] = [
        Self::Clicks,
        Self::Typing,
        Self::Send,
        Self::Attach,
        Self::Reactions,
        Self::Navigation,
        Self::Menus,
        Self::Switches,
        Self::Errors,
        Self::ScreenShare,
    ];

    /// The group of `sound`.
    #[must_use]
    pub const fn of(sound: InterfaceSound) -> Self {
        match sound {
            InterfaceSound::Press => Self::Clicks,
            InterfaceSound::SwitchOn | InterfaceSound::SwitchOff => Self::Switches,
            InterfaceSound::Open | InterfaceSound::Close => Self::Menus,
            InterfaceSound::Send => Self::Send,
            InterfaceSound::Attach => Self::Attach,
            InterfaceSound::Type | InterfaceSound::Delete => Self::Typing,
            InterfaceSound::React => Self::Reactions,
            InterfaceSound::Navigate => Self::Navigation,
            InterfaceSound::Error => Self::Errors,
            InterfaceSound::ShareStart | InterfaceSound::ShareStop => Self::ScreenShare,
        }
    }

    /// The sound the settings play to let you hear the group.
    #[must_use]
    pub const fn sample(self) -> InterfaceSound {
        match self {
            Self::Clicks => InterfaceSound::Press,
            Self::Switches => InterfaceSound::SwitchOn,
            Self::Menus => InterfaceSound::Open,
            Self::Send => InterfaceSound::Send,
            Self::Attach => InterfaceSound::Attach,
            Self::Typing => InterfaceSound::Type,
            Self::Reactions => InterfaceSound::React,
            Self::Navigation => InterfaceSound::Navigate,
            Self::Errors => InterfaceSound::Error,
            Self::ScreenShare => InterfaceSound::ShareStart,
        }
    }

    /// Its stored name, the same on both clients.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Clicks => "clicks",
            Self::Switches => "switches",
            Self::Menus => "menus",
            Self::Send => "send",
            Self::Attach => "attach",
            Self::Typing => "typing",
            Self::Reactions => "reactions",
            Self::Navigation => "navigation",
            Self::Errors => "errors",
            Self::ScreenShare => "screen-share",
        }
    }

    /// The group stored as `key`, if it is one.
    #[must_use]
    pub fn of_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|group| group.key() == key)
    }
}

/// Muted groups as stored: their keys, comma-separated, in the settings' order.
#[must_use]
pub fn muted_groups_as_text(muted: &[InterfaceSoundGroup]) -> String {
    InterfaceSoundGroup::ALL
        .into_iter()
        .filter(|group| muted.contains(group))
        .map(InterfaceSoundGroup::key)
        .collect::<Vec<_>>()
        .join(",")
}

/// Muted groups read back; unknown names (a newer client's) are skipped.
#[must_use]
pub fn muted_groups_of_text(text: &str) -> Vec<InterfaceSoundGroup> {
    InterfaceSoundGroup::ALL
        .into_iter()
        .filter(|group| text.split(',').any(|key| key.trim() == group.key()))
        .collect()
}

/// The interface sounds' volume when nothing was chosen: as they were recorded.
pub const DEFAULT_INTERFACE_SOUND_VOLUME_PERCENT: u32 = 100;
/// Settings, Sounds moves the volume by this much.
pub const INTERFACE_SOUND_VOLUME_STEP_PERCENT: u32 = 5;

/// The volume as stored read back: a whole percentage up to 100, else the default.
#[must_use]
pub fn interface_sound_volume_of_text(text: &str) -> u32 {
    text.trim()
        .parse::<u32>()
        .map_or(DEFAULT_INTERFACE_SOUND_VOLUME_PERCENT, |percent| {
            percent.min(100)
        })
}

/// What the samples are multiplied by at `volume_percent`: the square, since loudness is heard
/// that way, so the middle of the slider sounds about half as loud.
#[must_use]
pub fn interface_sound_gain(volume_percent: u32) -> f32 {
    // A percentage up to 100: exact in `f32`.
    #[allow(clippy::cast_precision_loss)]
    let fraction = volume_percent.min(100) as f32 / 100.0;
    fraction * fraction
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
    fn the_volume_reads_back_whole_and_at_most_full() {
        assert_eq!(interface_sound_volume_of_text("40"), 40);
        assert_eq!(interface_sound_volume_of_text(" 0 "), 0);
        assert_eq!(interface_sound_volume_of_text("250"), 100);
        for unreadable in ["", "-5", "half", "0.5"] {
            assert_eq!(
                interface_sound_volume_of_text(unreadable),
                DEFAULT_INTERFACE_SOUND_VOLUME_PERCENT
            );
        }
    }

    #[test]
    fn the_gain_follows_the_square_of_the_volume() {
        assert!((interface_sound_gain(100) - 1.0).abs() < f32::EPSILON);
        assert!((interface_sound_gain(50) - 0.25).abs() < f32::EPSILON);
        assert!(interface_sound_gain(0).abs() < f32::EPSILON);
        assert!((interface_sound_gain(180) - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn every_sound_has_a_group_and_every_group_a_sample_of_its_own() {
        for sound in InterfaceSound::ALL {
            let _ = InterfaceSoundGroup::of(sound);
        }
        for group in InterfaceSoundGroup::ALL {
            assert_eq!(InterfaceSoundGroup::of(group.sample()), group);
            assert_eq!(InterfaceSoundGroup::of_key(group.key()), Some(group));
        }
    }

    #[test]
    fn muted_groups_round_trip_and_skip_unknown_names() {
        let muted = [InterfaceSoundGroup::Typing, InterfaceSoundGroup::Clicks];
        let text = muted_groups_as_text(&muted);
        assert_eq!(text, "clicks,typing");
        assert_eq!(
            muted_groups_of_text("typing, future-sound,clicks"),
            [InterfaceSoundGroup::Clicks, InterfaceSoundGroup::Typing]
        );
        assert_eq!(muted_groups_of_text(""), Vec::new());
    }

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
