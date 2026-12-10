//! `Melli.svelte` (DESIGN.md §2.10): Melli, the Mellow mascot and logo, drawn as vector paths in
//! the web's 256-unit viewBox, part for part, so it stays sharp at every size and zoom. A state only
//! shows, hides or restyles parts: loops restart from rest when the state changes, poses (eyes,
//! face, colours, marks) ease over `component.melli.state-change-duration`, and the puffs keep their
//! angle while they pause. Under reduced motion (or `still`) Melli shows the still pose of its state
//! and requests no frame. Decorative: the host names what Melli stands for.
//!
//! Cost: each Melli is a cached view, and every animated Melli shares one timer at 30 frames a
//! second, which stops when no Melli was drawn since its last tick (a hidden or minimized window
//! gets no frames). Melli rests, asking for no frame, while its window is in the background, while
//! its host says it is covered and while the messages scroll; its time stands still meanwhile, so
//! it plays on from the same frame. GPUI still redraws the views around a notified view, so a host that wants a
//! Melli frame to cost only the Melli puts its own heavy panes in cached views.
//!
//! The states are the ones a desktop host can show today: the Home button's rule (`idle`,
//! `connecting`, `connection-lost`, `notification`, `do-not-disturb`) and `incoming-call` (the
//! incoming call card and Home while a call rings), plus the chime and Home's hover and press. The
//! web's in-call, update and sleeping states are not wired on the desktop yet (§2.10).

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, ElementId, Global, Hsla, IntoElement, PathBuilder, Pixels, Render,
    RenderOnce, Rgba, StyleRefinement, Styled as _, Subscription, Task, WeakEntity, Window, canvas,
    point, px, rgba,
};
use gpui_base::motion::Easing;

use super::easing;
use crate::session::ConnectionStatus;
use crate::theme::tokens::{
    COMPONENT_MELLI_BLINK_DURATION, COMPONENT_MELLI_CHIME_DURATION, COMPONENT_MELLI_FLOAT_DURATION,
    COMPONENT_MELLI_HOP_DURATION, COMPONENT_MELLI_PUFF_SPIN_DURATION,
    COMPONENT_MELLI_RAIN_DURATION, COMPONENT_MELLI_RING_DURATION, COMPONENT_MELLI_SLEEP_DURATION,
    COMPONENT_MELLI_STATE_CHANGE_DURATION, COMPONENT_MELLI_STATE_CHANGE_EASING,
    COMPONENT_MELLI_WAIT_DURATION, Delay,
};
use crate::theme::{length, theme};

/// What Melli is showing (`melli.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MelliState {
    /// Nothing to report: the logo.
    #[default]
    Idle,
    /// Connecting: looks up at three dots that rise in turn.
    Connecting,
    /// The connection dropped and the client reconnects: overcast, heavy eyes, raining.
    ConnectionLost,
    /// Unread conversations or mentions: happy eyes, blush, two sparkles.
    Notification,
    /// Do not disturb: eyes closed under a crossed-out bell, a slow breath.
    DoNotDisturb,
    /// A call rings the reader (ADR-0062): wide eyes, rocking like a ringing phone.
    IncomingCall,
}

impl MelliState {
    /// Every state, in the gallery's order.
    pub const ALL: [Self; 6] = [
        Self::Idle,
        Self::Connecting,
        Self::ConnectionLost,
        Self::Notification,
        Self::DoNotDisturb,
        Self::IncomingCall,
    ];

    /// The web's name, for the gallery and logs.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Connecting => "connecting",
            Self::ConnectionLost => "connection-lost",
            Self::Notification => "notification",
            Self::DoNotDisturb => "do-not-disturb",
            Self::IncomingCall => "incoming-call",
        }
    }

    /// The Home button's Melli (`homeMelliState`): connection trouble first, then Do not disturb
    /// (quiet even with unread messages or a call ringing), then a call ringing the reader, then
    /// something for the reader.
    #[must_use]
    pub fn for_home(
        status: ConnectionStatus,
        is_do_not_disturb: bool,
        is_call_ringing: bool,
        has_something_for_the_reader: bool,
    ) -> Self {
        match status {
            ConnectionStatus::Reconnecting => Self::ConnectionLost,
            ConnectionStatus::Connecting => Self::Connecting,
            ConnectionStatus::Connected | ConnectionStatus::SignedOut => {
                if is_do_not_disturb {
                    Self::DoNotDisturb
                } else if is_call_ringing {
                    Self::IncomingCall
                } else if has_something_for_the_reader {
                    Self::Notification
                } else {
                    Self::Idle
                }
            }
        }
    }

    /// Whether the puffs turn; they pause (keeping their angle) while the connection is lost and
    /// in Do not disturb.
    fn are_puffs_turning(self) -> bool {
        !matches!(self, Self::ConnectionLost | Self::DoNotDisturb)
    }

    /// How tall the eyes stand (`.eyes`, from their base): heavy while the connection is lost,
    /// wide while a call rings, bright under the pointer otherwise.
    fn eyes_scale_y(self, is_hovered: bool) -> f32 {
        match self {
            Self::ConnectionLost => 0.45,
            Self::IncomingCall => 1.18,
            _ if is_hovered => 1.14,
            _ => 1.0,
        }
    }

    /// The parts a state shows or restyles; these ease between states.
    fn pose(self) -> Pose {
        let rest = Pose {
            face_offset: (0.0, 0.0),
            eyes_opacity: 1.0,
            happy_eyes_opacity: 0.0,
            closed_eyes_opacity: 0.0,
            blush_opacity: 0.0,
            overcast: 0.0,
            dots_opacity: 0.0,
            drops_opacity: 0.0,
            sparkle_opacity: 0.0,
            bell_opacity: 0.0,
            rings_opacity: 0.0,
        };
        match self {
            Self::Idle => rest,
            Self::Connecting => Pose {
                face_offset: (1.0, -5.0),
                dots_opacity: 1.0,
                ..rest
            },
            Self::ConnectionLost => Pose {
                overcast: 1.0,
                drops_opacity: 1.0,
                ..rest
            },
            Self::Notification => Pose {
                eyes_opacity: 0.0,
                happy_eyes_opacity: 1.0,
                blush_opacity: 1.0,
                sparkle_opacity: 1.0,
                ..rest
            },
            Self::DoNotDisturb => Pose {
                eyes_opacity: 0.0,
                closed_eyes_opacity: 1.0,
                bell_opacity: 1.0,
                ..rest
            },
            Self::IncomingCall => Pose {
                rings_opacity: 1.0,
                ..rest
            },
        }
    }
}

/// The values that ease between states (CSS transitions in `Melli.svelte`).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pose {
    face_offset: (f32, f32),
    eyes_opacity: f32,
    happy_eyes_opacity: f32,
    closed_eyes_opacity: f32,
    blush_opacity: f32,
    /// 0 is the cream cloud, 1 the overcast one.
    overcast: f32,
    dots_opacity: f32,
    drops_opacity: f32,
    sparkle_opacity: f32,
    bell_opacity: f32,
    /// The phone's rings on both sides (incoming call).
    rings_opacity: f32,
}

fn mix(from: f32, to: f32, progress: f32) -> f32 {
    from + (to - from) * progress
}

impl Pose {
    fn towards(self, to: Self, progress: f32) -> Self {
        let at = |from: f32, target: f32| mix(from, target, progress);
        Self {
            face_offset: (
                at(self.face_offset.0, to.face_offset.0),
                at(self.face_offset.1, to.face_offset.1),
            ),
            eyes_opacity: at(self.eyes_opacity, to.eyes_opacity),
            happy_eyes_opacity: at(self.happy_eyes_opacity, to.happy_eyes_opacity),
            closed_eyes_opacity: at(self.closed_eyes_opacity, to.closed_eyes_opacity),
            blush_opacity: at(self.blush_opacity, to.blush_opacity),
            overcast: at(self.overcast, to.overcast),
            dots_opacity: at(self.dots_opacity, to.dots_opacity),
            drops_opacity: at(self.drops_opacity, to.drops_opacity),
            sparkle_opacity: at(self.sparkle_opacity, to.sparkle_opacity),
            bell_opacity: at(self.bell_opacity, to.bell_opacity),
            rings_opacity: at(self.rings_opacity, to.rings_opacity),
        }
    }
}

/// Where a loop is, from 0 to 1. The elapsed time is taken modulo the loop before dividing, so the
/// motion stays smooth however long the app runs.
fn cycle(elapsed: Duration, period: Delay) -> f32 {
    let period_ms = u128::from(period.0.max(1));
    let within = elapsed.as_millis() % period_ms;
    // Both are below the period, a few seconds: exact in an f32.
    #[allow(clippy::cast_precision_loss)]
    let progress = within as f32 / period_ms as f32;
    progress
}

/// Where a loop is when it started `offset_fraction` of its period later (positive, the web's
/// `animation-delay`) or earlier (negative). Before a delayed loop starts, the part shows its rest
/// value: `None`. Whole milliseconds until the last step, so a month-old clock is as exact as a
/// new one.
fn delayed(elapsed: Duration, period: Delay, offset_fraction: f32) -> Option<f32> {
    let period_ms = i128::from(period.0.max(1));
    // The offsets are fractions of a few-second period: well inside an f32's exact range.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let offset_ms = (period.0 as f32 * offset_fraction).round() as i128;
    let elapsed_ms = i128::try_from(elapsed.as_millis()).unwrap_or(i128::MAX / 2);
    let shifted_ms = elapsed_ms - offset_ms;
    if shifted_ms < 0 {
        return None;
    }
    // Both are below the period, a few seconds: exact in an f32.
    #[allow(clippy::cast_precision_loss)]
    let progress = (shifted_ms % period_ms) as f32 / period_ms as f32;
    Some(progress)
}

/// A value keyframes and transitions move: part by part, as a browser interpolates matching
/// transform functions.
trait Mix: Copy + Default {
    fn mix(self, to: Self, progress: f32) -> Self;
}

impl Mix for f32 {
    fn mix(self, to: Self, progress: f32) -> Self {
        mix(self, to, progress)
    }
}

/// A CSS transform as `Melli.svelte` writes them, `translate(x, y) rotate(degrees) scale(x, y)`,
/// in viewBox units, applied about a `transform-origin`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Transform {
    offset: (f32, f32),
    degrees: f32,
    scale: (f32, f32),
}

impl Default for Transform {
    fn default() -> Self {
        Self::NONE
    }
}

impl Mix for Transform {
    fn mix(self, to: Self, progress: f32) -> Self {
        Self {
            offset: (
                mix(self.offset.0, to.offset.0, progress),
                mix(self.offset.1, to.offset.1, progress),
            ),
            degrees: mix(self.degrees, to.degrees, progress),
            scale: (
                mix(self.scale.0, to.scale.0, progress),
                mix(self.scale.1, to.scale.1, progress),
            ),
        }
    }
}

impl Transform {
    const NONE: Self = Self {
        offset: (0.0, 0.0),
        degrees: 0.0,
        scale: (1.0, 1.0),
    };

    /// `translate(x, y)`.
    const fn translate(x: f32, y: f32) -> Self {
        Self {
            offset: (x, y),
            degrees: 0.0,
            scale: (1.0, 1.0),
        }
    }

    /// `scale(x, y)`.
    const fn scale(x: f32, y: f32) -> Self {
        Self {
            offset: (0.0, 0.0),
            degrees: 0.0,
            scale: (x, y),
        }
    }

    /// `scaleX(x)`: the ground shadow widening or narrowing.
    const fn scale_x(x: f32) -> Self {
        Self::scale(x, 1.0)
    }

    /// `rotate(degrees)`.
    const fn rotate(degrees: f32) -> Self {
        Self {
            offset: (0.0, 0.0),
            degrees,
            scale: (1.0, 1.0),
        }
    }

    /// `scale(size) rotate(degrees)`: a sparkle popping and spinning.
    const fn popped(size: f32, degrees: f32) -> Self {
        Self {
            offset: (0.0, 0.0),
            degrees,
            scale: (size, size),
        }
    }

    /// Followed by `rotate(degrees)`.
    const fn with_rotation(self, degrees: f32) -> Self {
        Self { degrees, ..self }
    }

    /// Followed by `scale(x, y)`.
    const fn with_scale(self, x: f32, y: f32) -> Self {
        Self {
            scale: (x, y),
            ..self
        }
    }

    /// The map with its `transform-origin` at `origin`.
    fn about(self, origin: (f32, f32)) -> Affine {
        let (x, y) = origin;
        Affine::scale_about(self.scale.0, self.scale.1, x, y)
            .then(Affine::rotation_about(self.degrees, x, y))
            .then(Affine::translation(self.offset.0, self.offset.1))
    }
}

/// One animated part: its transform and opacity; at rest untransformed and opaque, the state's
/// pose deciding whether it shows.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Part {
    transform: Transform,
    opacity: f32,
}

impl Part {
    const REST: Self = Self {
        transform: Transform::NONE,
        opacity: 1.0,
    };

    /// `progress` of the way through its keyframes. The transform and the opacity have their own
    /// stops: each property keeps only the keyframes that set it.
    fn at(
        progress: f32,
        transforms: &[(f32, Transform)],
        opacities: &[(f32, f32)],
        easing: &Easing,
    ) -> Self {
        Self {
            transform: keyframes(progress, transforms, easing),
            opacity: keyframes(progress, opacities, easing),
        }
    }
}

/// A CSS keyframe track: `(offset, value)` stops from 0 to 1, each segment eased by `easing`, as an
/// `animation-timing-function` applies per keyframe.
fn keyframes<T: Mix>(progress: f32, stops: &[(f32, T)], easing: &Easing) -> T {
    let Some(&(_, first)) = stops.first() else {
        return T::default();
    };
    let mut previous = (0.0, first);
    for &(offset, value) in stops {
        if progress <= offset {
            let span = offset - previous.0;
            if span <= f32::EPSILON {
                return value;
            }
            return previous
                .1
                .mix(value, easing.sample((progress - previous.0) / span));
        }
        previous = (offset, value);
    }
    previous.1
}

/// Where `.react`, `.chime-hop` and `.motion` pivot: the cloud's base.
const CLOUD_BASE: (f32, f32) = (128.0, 200.0);
/// Each outer puff's wobble (`jelly`), each a sixth of the loop ahead of the previous.
const JELLY_DURATION: Delay = Delay(2400);
/// The eyes looking around now and then (`glance`).
const GLANCE_DURATION: Delay = Delay(9000);
/// The outer ring of each side ripples this much after the inner one.
const RIPPLE_STAGGER_MS: u64 = 120;
/// Each chime spark bursts this much after the previous.
const SPARK_STAGGER_MS: u64 = 60;
/// `.react`'s spring (`--spring`) and its transitions: under the pointer, pressed, and the eyes'.
const SPRING: [f32; 4] = [0.34, 1.56, 0.64, 1.0];
const REACT_DURATION: Duration = Duration::from_millis(420);
const PRESS_DURATION: Duration = Duration::from_millis(90);
const EYES_DURATION: Duration = Duration::from_millis(260);
/// The one-shot pop when the pointer arrives (`hover-pop`).
const HOVER_POP_DURATION: Duration = Duration::from_millis(460);
/// `.react` in a hovered button: risen and stretched up; pressed: squashed flat.
const HOVERED_REACT: Transform = Transform::translate(0.0, -5.0).with_scale(0.98, 1.03);
const PRESSED_REACT: Transform = Transform::translate(0.0, 1.0).with_scale(1.09, 0.9);

/// `hover-pop`, `progress` of the way through: a quick squash, a pop up, then the hovered pose.
fn hover_pop(progress: f32) -> Transform {
    keyframes(
        progress,
        &[
            (0.0, Transform::NONE),
            (0.18, PRESSED_REACT),
            (0.46, Transform::translate(0.0, -9.0).with_scale(0.94, 1.07)),
            (0.72, Transform::translate(0.0, -4.0).with_scale(1.02, 0.98)),
            (1.0, HOVERED_REACT),
        ],
        &Easing::EaseOut,
    )
}

/// The looping values of one frame; all at rest (identity) in a still pose.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Loops {
    /// `.motion`: the cloud and face, about the cloud's base.
    motion: Transform,
    /// The ground shadow, about its centre.
    shadow: Part,
    /// `.look`: where the eyes look, moving the face's features.
    look: (f32, f32),
    blink_scale_y: f32,
    /// Each outer puff's wobble, about its own centre; the core keeps still.
    jelly: [f32; 6],
    /// Both cheeks' pulse, each about its own centre.
    blush_scale: (f32, f32),
    dots: [Part; 3],
    drops: [Part; 3],
    /// The ripples where the drops land.
    splashes: [Part; 3],
    /// The big sparkle, then the small one.
    stars: [Part; 2],
    /// The phone's rings: the inner then the outer arc on the left, then on the right.
    rings: [Part; 4],
    /// The crossed-out bell dozing, from its top.
    bell: Transform,
}

impl Loops {
    const REST: Self = Self {
        motion: Transform::NONE,
        shadow: Part::REST,
        look: (0.0, 0.0),
        blink_scale_y: 1.0,
        jelly: [1.0; 6],
        blush_scale: (1.0, 1.0),
        dots: [Part::REST; 3],
        drops: [Part::REST; 3],
        splashes: [Part::REST; 3],
        stars: [Part::REST; 2],
        rings: [Part::REST; 4],
        bell: Transform::NONE,
    };

    /// What a state sets outside its loops: a lost connection looks lower over a wider shadow.
    fn base(state: MelliState) -> Self {
        if state == MelliState::ConnectionLost {
            Self {
                look: (0.0, 3.0),
                shadow: Part {
                    transform: Transform::scale_x(1.06),
                    opacity: 1.0,
                },
                ..Self::REST
            }
        } else {
            Self::REST
        }
    }

    /// The loops of `state`, `elapsed` after it started (the keyframes of `Melli.svelte`). The
    /// puffs' wobble and the eyes' glance follow `puffs_elapsed`, how long the puffs have turned:
    /// they pause with them.
    fn at(state: MelliState, elapsed: Duration, puffs_elapsed: Duration) -> Self {
        let mut loops = Self::base(state);
        let ease_in_out = Easing::EaseInOut;
        loops.blink_scale_y = keyframes(
            cycle(elapsed, COMPONENT_MELLI_BLINK_DURATION),
            &[
                (0.0, 1.0),
                (0.4, 1.0),
                (0.425, 0.08),
                (0.445, 1.12),
                (0.46, 1.0),
                (0.86, 1.0),
                (0.88, 0.08),
                (0.9, 1.08),
                (0.92, 0.08),
                (0.94, 1.1),
                (1.0, 1.0),
            ],
            &Easing::Ease,
        );
        for (index, jelly) in loops.jelly.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let offset = -(index as f32) / 6.0;
            let progress = delayed(puffs_elapsed, JELLY_DURATION, offset).unwrap_or(0.0);
            *jelly = keyframes(
                progress,
                &[(0.0, 1.0), (0.5, 1.045), (1.0, 1.0)],
                &ease_in_out,
            );
        }
        if !matches!(state, MelliState::Connecting | MelliState::ConnectionLost) {
            loops.look = glance(cycle(puffs_elapsed, GLANCE_DURATION));
        }
        match state {
            MelliState::Idle => loops.float(elapsed),
            MelliState::Connecting => {
                loops.float(elapsed);
                loops.connect(elapsed);
            }
            MelliState::ConnectionLost => loops.rain(elapsed),
            MelliState::Notification => loops.hop(elapsed),
            MelliState::DoNotDisturb => loops.doze(elapsed),
            MelliState::IncomingCall => loops.ring(elapsed),
        }
        loops
    }

    /// `float` and `shadow-float`: a soft squash at the bottom, as on a cushion of air.
    fn float(&mut self, elapsed: Duration) {
        let progress = cycle(elapsed, COMPONENT_MELLI_FLOAT_DURATION);
        let ease_in_out = Easing::EaseInOut;
        let squashed = Transform::scale(1.025, 0.975);
        self.motion = keyframes(
            progress,
            &[
                (0.0, squashed),
                (0.14, Transform::translate(0.0, -1.0)),
                (
                    0.5,
                    Transform::translate(0.0, -9.0).with_scale(0.985, 1.015),
                ),
                (0.64, Transform::translate(0.0, -8.0)),
                (1.0, squashed),
            ],
            &ease_in_out,
        );
        self.shadow = Part::at(
            progress,
            &[
                (0.0, Transform::scale_x(1.04)),
                (0.5, Transform::scale_x(0.8)),
                (1.0, Transform::scale_x(1.04)),
            ],
            &[(0.0, 1.0), (0.5, 0.65), (1.0, 1.0)],
            &ease_in_out,
        );
    }

    /// `track` and `wait`: the eyes follow each dot as it pops up.
    fn connect(&mut self, elapsed: Duration) {
        let ease_in_out = Easing::EaseInOut;
        self.look = keyframes(
            cycle(elapsed, COMPONENT_MELLI_WAIT_DURATION),
            &[
                (0.0, Transform::translate(-4.0, 0.0)),
                (0.2, Transform::translate(0.0, -2.0)),
                (0.4, Transform::translate(4.0, -1.0)),
                (0.6, Transform::translate(7.0, 0.0)),
                (1.0, Transform::translate(-4.0, 0.0)),
            ],
            &ease_in_out,
        )
        .offset;
        for (index, dot) in self.dots.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let offset = index as f32 / 6.0;
            // A dot whose loop has not started yet shows its rest.
            if let Some(progress) = delayed(elapsed, COMPONENT_MELLI_WAIT_DURATION, offset) {
                let low = Transform::scale(0.7, 0.7);
                *dot = Part::at(
                    progress,
                    &[
                        (0.0, low),
                        (0.16, Transform::translate(0.0, -9.0).with_scale(1.28, 1.28)),
                        (0.3, Transform::translate(0.0, -6.0)),
                        (0.6, low),
                        (1.0, low),
                    ],
                    &[(0.0, 0.3), (0.16, 1.0), (0.3, 1.0), (0.6, 0.3), (1.0, 0.3)],
                    &ease_in_out,
                );
            }
        }
    }

    /// `sag`, `rain` and `splash`: heavy, a shiver now and then, drops that stretch and splash.
    fn rain(&mut self, elapsed: Duration) {
        let sagging = |x: f32| Transform::translate(x, 5.0).with_scale(1.035, 0.965);
        let settled = Transform::translate(0.0, 2.0).with_scale(1.01, 0.99);
        self.motion = keyframes(
            cycle(elapsed, Delay(COMPONENT_MELLI_RAIN_DURATION.0 * 2)),
            &[
                (0.0, settled),
                (0.4, sagging(0.0)),
                (0.58, sagging(0.0)),
                (0.61, sagging(-2.5)),
                (0.64, sagging(2.5)),
                (0.67, sagging(-1.5)),
                (0.7, sagging(1.0)),
                (0.74, Transform::translate(0.0, 6.0).with_scale(1.05, 0.95)),
                (1.0, settled),
            ],
            &Easing::EaseInOut,
        );
        for (index, (drop, splash)) in self
            .drops
            .iter_mut()
            .zip(self.splashes.iter_mut())
            .enumerate()
        {
            #[allow(clippy::cast_precision_loss)]
            let offset = -(index as f32) / 3.0;
            let progress = delayed(elapsed, COMPONENT_MELLI_RAIN_DURATION, offset).unwrap_or(0.0);
            *drop = Part::at(
                progress,
                &[
                    (0.0, Transform::translate(0.0, -24.0).with_scale(0.8, 0.8)),
                    (0.18, Transform::translate(0.0, -14.0).with_scale(0.9, 1.25)),
                    (0.78, Transform::translate(0.0, 10.0).with_scale(0.85, 1.35)),
                    (0.86, Transform::translate(0.0, 15.0).with_scale(1.4, 0.55)),
                    (1.0, Transform::translate(0.0, 15.0).with_scale(1.6, 0.3)),
                ],
                &[
                    (0.0, 0.0),
                    (0.18, 1.0),
                    (0.78, 1.0),
                    (0.86, 0.8),
                    (1.0, 0.0),
                ],
                &Easing::EaseIn,
            );
            let small = Transform::scale(0.3, 0.3);
            *splash = Part::at(
                progress,
                &[
                    (0.0, small),
                    (0.82, small),
                    (0.88, Transform::scale(0.7, 0.7)),
                    (1.0, Transform::scale(1.5, 1.5)),
                ],
                &[(0.0, 0.0), (0.82, 0.0), (0.88, 0.9), (1.0, 0.0)],
                &Easing::EaseOut,
            );
        }
    }

    /// `happy-hop`, `shadow-hop`, `blush-pulse` and `twinkle`: a happy double hop, sparkles that
    /// pop and spin.
    fn hop(&mut self, elapsed: Duration) {
        let progress = cycle(elapsed, COMPONENT_MELLI_HOP_DURATION);
        let ease_in_out = Easing::EaseInOut;
        let none = Transform::NONE;
        self.motion = keyframes(
            progress,
            &[
                (0.0, none),
                (0.06, Transform::translate(0.0, 1.0).with_scale(1.08, 0.92)),
                (
                    0.16,
                    Transform::translate(0.0, -12.0).with_scale(0.95, 1.06),
                ),
                (
                    0.24,
                    Transform::translate(0.0, -13.0).with_scale(0.98, 1.02),
                ),
                (0.31, Transform::translate(0.0, 1.0).with_scale(1.07, 0.93)),
                (0.37, Transform::translate(0.0, -4.0).with_scale(0.99, 1.01)),
                (0.41, Transform::scale(1.02, 0.98)),
                (0.44, none),
                (1.0, none),
            ],
            &ease_in_out,
        );
        self.shadow = Part::at(
            progress,
            &[
                (0.0, none),
                (0.2, Transform::scale_x(0.72)),
                (0.31, Transform::scale_x(1.06)),
                (0.37, Transform::scale_x(0.9)),
                (0.44, none),
                (1.0, none),
            ],
            &[(0.0, 1.0), (0.2, 0.5), (1.0, 1.0)],
            &ease_in_out,
        );
        self.blush_scale = keyframes(
            progress,
            &[
                (0.0, none),
                (0.31, Transform::scale(1.25, 1.1)),
                (0.44, none),
                (1.0, none),
            ],
            &ease_in_out,
        )
        .scale;
        for (index, star) in self.stars.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let offset = -(index as f32) / 2.0;
            let progress = delayed(elapsed, COMPONENT_MELLI_HOP_DURATION, offset).unwrap_or(0.0);
            *star = Part::at(
                progress,
                &[
                    (0.0, Transform::popped(0.0, -30.0)),
                    (0.12, Transform::popped(1.35, 20.0)),
                    (0.22, Transform::popped(0.92, 40.0)),
                    (0.3, Transform::popped(1.0, 45.0)),
                    (0.58, Transform::popped(1.0, 60.0)),
                    (0.72, Transform::popped(0.0, 100.0)),
                    (1.0, Transform::popped(0.0, 100.0)),
                ],
                &[
                    (0.0, 0.0),
                    (0.12, 1.0),
                    (0.58, 1.0),
                    (0.72, 0.0),
                    (1.0, 0.0),
                ],
                &Easing::EaseOut,
            );
        }
    }

    /// `breathe`, `shadow-breathe` and `doze`: a deep slow breath with a sleepy lean, the bell
    /// dozing.
    fn doze(&mut self, elapsed: Duration) {
        let progress = cycle(elapsed, COMPONENT_MELLI_SLEEP_DURATION);
        let ease_in_out = Easing::EaseInOut;
        let none = Transform::NONE;
        let leaning = Transform::rotate(-2.0).with_scale(1.055, 0.945);
        self.motion = keyframes(
            progress,
            &[(0.0, none), (0.45, leaning), (0.55, leaning), (1.0, none)],
            &ease_in_out,
        );
        self.shadow.transform = keyframes(
            progress,
            &[
                (0.0, none),
                (0.45, Transform::scale_x(1.08)),
                (0.55, Transform::scale_x(1.08)),
                (1.0, none),
            ],
            &ease_in_out,
        );
        self.bell = keyframes(
            progress,
            &[
                (0.0, Transform::rotate(-4.0)),
                (0.5, Transform::translate(0.0, 2.0).with_rotation(6.0)),
                (1.0, Transform::rotate(-4.0)),
            ],
            &ease_in_out,
        );
    }

    /// `ring`, `shadow-ring` and `ripple-left`/`ripple-right`: rocking bursts with a hop, rings
    /// rippling outwards.
    fn ring(&mut self, elapsed: Duration) {
        let period = COMPONENT_MELLI_RING_DURATION;
        let progress = cycle(elapsed, period);
        let ease_in_out = Easing::EaseInOut;
        let none = Transform::NONE;
        let rocked = |y: f32, degrees: f32| Transform::translate(0.0, y).with_rotation(degrees);
        self.motion = keyframes(
            progress,
            &[
                (0.0, none),
                (0.03, Transform::translate(0.0, 2.0).with_scale(1.06, 0.94)),
                (0.07, rocked(-8.0, -11.0)),
                (0.11, rocked(-8.0, 11.0)),
                (0.15, rocked(-6.0, -10.0)),
                (0.19, rocked(-4.0, 9.0)),
                (0.24, rocked(-1.0, -5.0)),
                (0.29, rocked(1.0, 3.0).with_scale(1.03, 0.97)),
                (0.33, Transform::rotate(-1.0)),
                (0.36, none),
                (1.0, none),
            ],
            &ease_in_out,
        );
        self.shadow = Part::at(
            progress,
            &[
                (0.0, none),
                (0.09, Transform::scale_x(0.78)),
                (0.29, Transform::scale_x(1.04)),
                (0.36, none),
                (1.0, none),
            ],
            &[(0.0, 1.0), (0.09, 0.6), (1.0, 1.0)],
            &ease_in_out,
        );
        // Both are a few hundred milliseconds: exact in an f32.
        #[allow(clippy::cast_precision_loss)]
        let stagger = RIPPLE_STAGGER_MS as f32 / period.0.max(1) as f32;
        for (index, ring) in self.rings.iter_mut().enumerate() {
            // The left arcs ripple out to the left, the right ones to the right.
            let outwards = if index < 2 { -1.0 } else { 1.0 };
            let offset = if index % 2 == 1 { stagger } else { 0.0 };
            // An outer arc whose loop has not started yet shows its rest.
            if let Some(progress) = delayed(elapsed, period, offset) {
                let far = Transform::translate(10.0 * outwards, 0.0).with_scale(1.15, 1.15);
                *ring = Part::at(
                    progress,
                    &[
                        (
                            0.0,
                            Transform::translate(-6.0 * outwards, 0.0).with_scale(0.85, 0.85),
                        ),
                        (0.55, far),
                        (1.0, far),
                    ],
                    &[(0.0, 0.0), (0.12, 1.0), (0.55, 0.0), (1.0, 0.0)],
                    &Easing::EaseOut,
                );
            }
        }
    }

    /// The still pose's loops: at rest, but a ringing phone stays tilted, as the web's
    /// `.is-still[data-state="incoming-call"]`.
    fn still(state: MelliState) -> Self {
        let base = Self::base(state);
        if state == MelliState::IncomingCall {
            Self {
                motion: Transform::rotate(-10.0),
                ..base
            }
        } else {
            base
        }
    }
}

/// `glance`, `progress` of the way through: now and then the eyes look left, then right.
fn glance(progress: f32) -> (f32, f32) {
    let none = Transform::NONE;
    let left = Transform::translate(-6.0, 0.0);
    let right = Transform::translate(6.0, -1.0);
    keyframes(
        progress,
        &[
            (0.0, none),
            (0.58, none),
            (0.63, left),
            (0.72, left),
            (0.77, right),
            (0.88, right),
            (0.94, none),
            (1.0, none),
        ],
        &Easing::EaseInOut,
    )
    .offset
}

/// What one frame draws: the pose, the loops, the puffs' angle, the chime, if one plays, and how
/// Melli answers the host's pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MelliFrame {
    pose: Pose,
    loops: Loops,
    puff_degrees: f32,
    chime: Option<Chime>,
    /// `.react`, wrapping the chime's hop, about the cloud's base.
    react: Transform,
    eyes_scale_y: f32,
    /// Something quick plays (the chime, the pointer's pop or spring): the larger Melli's rate.
    is_quick: bool,
}

/// The chime (`chime-hop`, `shadow-chime`, `bell-swing` and `spark` in `Melli.svelte`), over any
/// state: crouch, launch, hang, land with a squash and a little rebound; the bell pops in and
/// swings, three sparks burst around it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Chime {
    /// `.chime-hop`, about the cloud's base.
    hop: Transform,
    shadow: Part,
    /// The bell, from its top.
    bell: Part,
    sparks: [Part; 3],
}

impl Chime {
    /// The chime `progress` of the way through, from 0 to 1.
    fn at(progress: f32) -> Self {
        let none = Transform::NONE;
        let hop = keyframes(
            progress,
            &[
                (0.0, none),
                (0.09, Transform::translate(0.0, 2.0).with_scale(1.13, 0.85)),
                (0.2, Transform::translate(0.0, -22.0).with_scale(0.9, 1.13)),
                (0.3, Transform::translate(0.0, -25.0).with_scale(0.98, 1.02)),
                (0.42, Transform::translate(0.0, 1.0).with_scale(1.12, 0.88)),
                (0.52, Transform::translate(0.0, -7.0).with_scale(0.97, 1.04)),
                (0.62, Transform::scale(1.04, 0.96)),
                (0.7, Transform::scale(0.99, 1.01)),
                (0.76, none),
                (1.0, none),
            ],
            &Easing::Linear,
        );
        let shadow = Part::at(
            progress,
            &[
                (0.0, none),
                (0.09, Transform::scale_x(1.1)),
                (0.28, Transform::scale_x(0.66)),
                (0.42, Transform::scale_x(1.12)),
                (0.52, Transform::scale_x(0.9)),
                (0.76, none),
                (1.0, none),
            ],
            &[(0.0, 1.0), (0.28, 0.45), (1.0, 1.0)],
            &Easing::Linear,
        );
        let bell = Part::at(
            progress,
            &[
                (0.0, Transform::scale(0.3, 0.3)),
                (0.1, Transform::scale(1.25, 1.25)),
                (0.16, none),
                (0.26, Transform::rotate(-24.0)),
                (0.38, Transform::rotate(18.0)),
                (0.5, Transform::rotate(-10.0)),
                (0.62, Transform::rotate(5.0)),
                (0.74, Transform::rotate(-2.0)),
                (0.84, none),
                (1.0, Transform::scale(0.6, 0.6)),
            ],
            &[(0.0, 0.0), (0.1, 1.0), (0.84, 1.0), (1.0, 0.0)],
            &Easing::EaseInOut,
        );
        // A few hundred milliseconds and their multiples: exact in an f32.
        #[allow(clippy::cast_precision_loss)]
        let stagger = SPARK_STAGGER_MS as f32 / COMPONENT_MELLI_CHIME_DURATION.0.max(1) as f32;
        let sparks = std::array::from_fn(|index| {
            // `animation-fill-mode: both`: hidden before its delay.
            #[allow(clippy::cast_precision_loss)]
            let progress = (progress - index as f32 * stagger).clamp(0.0, 1.0);
            let hidden = Transform::popped(0.0, 0.0);
            Part::at(
                progress,
                &[
                    (0.0, hidden),
                    (0.14, hidden),
                    (0.24, Transform::popped(1.3, 45.0)),
                    (0.34, Transform::popped(1.0, 70.0)),
                    (0.6, Transform::popped(0.0, 140.0)),
                    (1.0, Transform::popped(0.0, 140.0)),
                ],
                &[(0.0, 0.0), (0.14, 0.0), (0.24, 1.0), (0.6, 0.0), (1.0, 0.0)],
                &Easing::EaseOut,
            )
        });
        Self {
            hop,
            shadow,
            bell,
            sparks,
        }
    }
}

/// A CSS transition on Melli's spring: from the value shown when the target changed.
#[derive(Debug, Clone, Copy)]
struct Eased<T> {
    from: T,
    to: T,
    started_at: Instant,
    duration: Duration,
}

impl<T: Mix> Eased<T> {
    fn settled(value: T, now: Instant) -> Self {
        Self::towards(value, value, now, Duration::ZERO)
    }

    fn towards(from: T, to: T, now: Instant, duration: Duration) -> Self {
        Self {
            from,
            to,
            started_at: now,
            duration,
        }
    }

    fn progress(&self, now: Instant) -> f32 {
        if self.duration.is_zero() {
            return 1.0;
        }
        now.saturating_duration_since(self.started_at).as_secs_f32() / self.duration.as_secs_f32()
    }

    fn at(&self, now: Instant) -> T {
        let progress = self.progress(now);
        if progress >= 1.0 {
            return self.to;
        }
        self.from.mix(self.to, easing(SPRING).sample(progress))
    }

    fn is_moving(&self, now: Instant) -> bool {
        self.progress(now) < 1.0
    }
}

/// The host's pointer: over Melli's button, and holding it down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Pointer {
    is_hovered: bool,
    is_pressed: bool,
}

/// Between frames: when the state's loop started, the pose eased from, the puffs' turn, the chime
/// and the pointer's springs.
#[derive(Debug, Clone, Copy)]
struct MelliClock {
    state: MelliState,
    loop_started: Instant,
    pose_from: Pose,
    pose_changed_at: Option<Instant>,
    /// How long the puffs had turned when they last paused or resumed.
    puffs_turned: Duration,
    puffs_resumed_at: Option<Instant>,
    /// The host's chime count last seen: only an increase after the first frame plays the chime.
    chimes_seen: Option<u64>,
    chime_started_at: Option<Instant>,
    react: Eased<Transform>,
    hover_pop_started_at: Option<Instant>,
    /// Hovered and not pressed at the last frame: each new lift plays `hover-pop`.
    was_lifted: bool,
    eyes: Eased<f32>,
    /// Melli rests on its last frame (window in the background, host covered): its time stands
    /// still, so a new state shows at once and no chime starts.
    is_resting: bool,
}

impl MelliClock {
    fn new(state: MelliState, now: Instant) -> Self {
        Self {
            state,
            loop_started: now,
            pose_from: state.pose(),
            pose_changed_at: None,
            puffs_turned: Duration::ZERO,
            puffs_resumed_at: state.are_puffs_turning().then_some(now),
            chimes_seen: None,
            chime_started_at: None,
            react: Eased::settled(Transform::NONE, now),
            hover_pop_started_at: None,
            was_lifted: false,
            eyes: Eased::settled(state.eyes_scale_y(false), now),
            is_resting: false,
        }
    }

    /// Where the chime is, from 0 to 1, or `None` when none plays. Each increase of `chimes`
    /// starts one; an increase during a chime does not restart it, and a still Melli never chimes.
    fn chime_progress(&mut self, chimes: u64, now: Instant, is_still: bool) -> Option<f32> {
        let duration = Duration::from_millis(COMPONENT_MELLI_CHIME_DURATION.0.max(1));
        let progress = |started_at: Instant| {
            #[allow(clippy::cast_precision_loss)]
            let progress = now.saturating_duration_since(started_at).as_millis() as f32
                / duration.as_millis() as f32;
            progress
        };
        self.chime_started_at = self
            .chime_started_at
            .filter(|&started_at| progress(started_at) < 1.0);
        let has_increased = self.chimes_seen.is_some_and(|seen| chimes > seen);
        self.chimes_seen = Some(chimes);
        if is_still {
            self.chime_started_at = None;
            return None;
        }
        if has_increased && self.chime_started_at.is_none() && !self.is_resting {
            self.chime_started_at = Some(now);
        }
        self.chime_started_at.map(progress)
    }

    /// Where `hover-pop` is, from 0 to 1, or `None` when it does not play.
    fn hover_pop_progress(&self, now: Instant) -> Option<f32> {
        let started_at = self.hover_pop_started_at?;
        let progress = now.saturating_duration_since(started_at).as_secs_f32()
            / HOVER_POP_DURATION.as_secs_f32();
        (progress < 1.0).then_some(progress)
    }

    /// `.react` now: the pop while it plays (an animation wins over a transition), else its spring.
    fn shown_react(&self, now: Instant) -> Transform {
        self.hover_pop_progress(now)
            .map_or_else(|| self.react.at(now), hover_pop)
    }

    /// Takes in the pointer and returns `.react` now. Pressing squashes on a quick spring; each
    /// lift (the pointer arriving, or a release under it) plays `hover-pop` once.
    fn react_to(&mut self, pointer: Pointer, now: Instant) -> Transform {
        let (target, duration) = if pointer.is_pressed {
            (PRESSED_REACT, PRESS_DURATION)
        } else if pointer.is_hovered {
            (HOVERED_REACT, REACT_DURATION)
        } else {
            (Transform::NONE, REACT_DURATION)
        };
        if target != self.react.to {
            self.react = Eased::towards(self.shown_react(now), target, now, duration);
        }
        let is_lifted = pointer.is_hovered && !pointer.is_pressed;
        if !is_lifted {
            self.hover_pop_started_at = None;
        } else if !self.was_lifted {
            self.hover_pop_started_at = Some(now);
        }
        self.was_lifted = is_lifted;
        self.shown_react(now)
    }

    fn shown_pose(&self, now: Instant) -> Pose {
        let target = self.state.pose();
        let Some(changed_at) = self.pose_changed_at else {
            return target;
        };
        #[allow(clippy::cast_precision_loss)]
        let progress = now.saturating_duration_since(changed_at).as_millis() as f32
            / COMPONENT_MELLI_STATE_CHANGE_DURATION.0.max(1) as f32;
        if progress >= 1.0 {
            return target;
        }
        let curve = easing(COMPONENT_MELLI_STATE_CHANGE_EASING);
        self.pose_from.towards(target, curve.sample(progress))
    }

    /// How long the puffs have turned, pauses left out.
    fn puffs_turned_at(&self, now: Instant) -> Duration {
        self.puffs_turned
            + self.puffs_resumed_at.map_or(Duration::ZERO, |resumed_at| {
                now.saturating_duration_since(resumed_at)
            })
    }

    fn puff_degrees_at(&self, now: Instant) -> f32 {
        360.0
            * cycle(
                self.puffs_turned_at(now),
                COMPONENT_MELLI_PUFF_SPIN_DURATION,
            )
    }

    /// Takes in the state shown now and the host's pointer, and returns the frame to draw. A still
    /// Melli changes pose at once and shows its loops at rest, without chime or pointer motion.
    fn frame(
        &mut self,
        state: MelliState,
        chimes: u64,
        pointer: Pointer,
        now: Instant,
        is_still: bool,
    ) -> MelliFrame {
        let chime = self.chime_progress(chimes, now, is_still).map(Chime::at);
        if state != self.state {
            self.pose_from = self.shown_pose(now);
            self.pose_changed_at = (!is_still && !self.is_resting).then_some(now);
            self.loop_started = now;
            self.puffs_turned = self.puffs_turned_at(now);
            self.puffs_resumed_at = state.are_puffs_turning().then_some(now);
            self.state = state;
        }
        if is_still {
            let eyes_scale_y = state.eyes_scale_y(false);
            self.react = Eased::settled(Transform::NONE, now);
            self.hover_pop_started_at = None;
            self.was_lifted = false;
            self.eyes = Eased::settled(eyes_scale_y, now);
            return MelliFrame {
                pose: state.pose(),
                loops: Loops::still(state),
                puff_degrees: 0.0,
                chime,
                react: Transform::NONE,
                eyes_scale_y,
                is_quick: false,
            };
        }
        let react = self.react_to(pointer, now);
        let eyes_target = state.eyes_scale_y(pointer.is_hovered);
        if (eyes_target - self.eyes.to).abs() > f32::EPSILON {
            self.eyes = Eased::towards(self.eyes.at(now), eyes_target, now, EYES_DURATION);
        }
        let mut loops = Loops::at(
            state,
            now.saturating_duration_since(self.loop_started),
            self.puffs_turned_at(now),
        );
        // The chime takes over the shadow, but not from a ringing phone: the web's rule order.
        if let Some(chime) = chime
            && state != MelliState::IncomingCall
        {
            loops.shadow = chime.shadow;
        }
        MelliFrame {
            pose: self.shown_pose(now),
            loops,
            puff_degrees: self.puff_degrees_at(now),
            chime,
            react,
            eyes_scale_y: self.eyes.at(now),
            is_quick: chime.is_some()
                || self.hover_pop_progress(now).is_some()
                || self.react.is_moving(now),
        }
    }
}

/// A 2D affine map `(x, y) -> (a x + c y + e, b x + d y + f)`, in viewBox units until the last
/// step maps them to the window.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Affine {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Affine {
    const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    fn translation(x: f32, y: f32) -> Self {
        Self {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }

    /// Applies `self`, then `next`.
    fn then(self, next: Self) -> Self {
        Self {
            a: next.a * self.a + next.c * self.b,
            b: next.b * self.a + next.d * self.b,
            c: next.a * self.c + next.c * self.d,
            d: next.b * self.c + next.d * self.d,
            e: next.a * self.e + next.c * self.f + next.e,
            f: next.b * self.e + next.d * self.f + next.f,
        }
    }

    /// CSS `scale(x, y)` with its `transform-origin` at `(origin_x, origin_y)`.
    fn scale_about(x: f32, y: f32, origin_x: f32, origin_y: f32) -> Self {
        Self::translation(-origin_x, -origin_y)
            .then(Self {
                a: x,
                d: y,
                ..Self::IDENTITY
            })
            .then(Self::translation(origin_x, origin_y))
    }

    /// CSS `rotate(degrees)` around `(origin_x, origin_y)`; clockwise on screen, as in SVG.
    fn rotation_about(degrees: f32, origin_x: f32, origin_y: f32) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self::translation(-origin_x, -origin_y)
            .then(Self {
                a: cos,
                b: sin,
                c: -sin,
                d: cos,
                ..Self::IDENTITY
            })
            .then(Self::translation(origin_x, origin_y))
    }

    fn apply(self, x: f32, y: f32) -> gpui::Point<Pixels> {
        point(
            px(self.a * x + self.c * y + self.e),
            px(self.b * x + self.d * y + self.f),
        )
    }

    /// How much the map scales lengths, for stroke widths.
    fn length_scale(self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }

    /// The scale of a map that keeps circles round (a uniform scale, a turn, a move), or `None`
    /// when it squashes them.
    fn circle_scale(self) -> Option<f32> {
        let is_similarity =
            (self.a - self.d).abs() < SHAPE_TOLERANCE && (self.b + self.c).abs() < SHAPE_TOLERANCE;
        is_similarity.then(|| self.a.hypot(self.b))
    }

    /// The scale of a map that keeps rectangles upright and their corners round (a uniform scale
    /// and a move), or `None`.
    fn upright_scale(self) -> Option<f32> {
        let is_upright = self.b.abs() < SHAPE_TOLERANCE && self.c.abs() < SHAPE_TOLERANCE;
        (is_upright && (self.a - self.d).abs() < SHAPE_TOLERANCE).then_some(self.a)
    }
}

/// How far from exact a map may be and still draw a circle or a pill as a rounded quad: far below
/// what a pixel shows at Melli's sizes.
const SHAPE_TOLERANCE: f32 = 1e-4;

/// The circle's Bézier constant: four cubic quarters within 0.03 % of a true circle.
const KAPPA: f32 = 0.552_284_7;
/// `stroke-width` of the eyes' arcs and the crossed-out bell.
const STROKE_WIDTH: f32 = 8.0;
const VIEW_BOX: f32 = 256.0;

/// The cloud: a core and six puffs; the outline is the same circles grown by `OUTLINE_WIDTH`.
const PUFF_CIRCLES: [(f32, f32, f32); 7] = [
    (128.0, 124.0, 62.0),
    (128.0, 78.0, 30.0),
    (167.8, 101.0, 30.0),
    (167.8, 147.0, 30.0),
    (128.0, 170.0, 30.0),
    (88.2, 147.0, 30.0),
    (88.2, 101.0, 30.0),
];
const OUTLINE_WIDTH: f32 = 6.0;
const DROP_CENTRES: [f32; 3] = [104.0, 128.0, 152.0];
/// The middle of each drop's box, where it stretches and squashes.
const DROP_MIDDLE_Y: f32 = 204.0;
/// The ripples where the drops land: under each drop, on the ground.
const SPLASH_Y: f32 = 222.0;
const SPLASH_RADII: (f32, f32) = (12.0, 3.5);
const SPLASH_STROKE_WIDTH: f32 = 4.0;
const SHADOW_CENTRE: (f32, f32) = (128.0, 222.0);
const DOT_CENTRES: [f32; 3] = [156.0, 180.0, 204.0];
/// The phone's rings (`M46 100Q34 124 46 148`, `M30 88Q14 124 30 160` and their mirrors): from,
/// control, to, and the middle of the arc's box, where it ripples from.
const RING_ARCS: [[(f32, f32); 4]; 4] = [
    [(46.0, 100.0), (34.0, 124.0), (46.0, 148.0), (43.0, 124.0)],
    [(30.0, 88.0), (14.0, 124.0), (30.0, 160.0), (26.0, 124.0)],
    [
        (210.0, 100.0),
        (222.0, 124.0),
        (210.0, 148.0),
        (213.0, 124.0),
    ],
    [
        (226.0, 88.0),
        (242.0, 124.0),
        (226.0, 160.0),
        (230.0, 124.0),
    ],
];
/// The bell's top, where it swings and dozes from.
const BELL_TOP: (f32, f32) = (192.0, 46.0);
/// The chime's sparks around the bell (`M166 40Q167.5 46.5 174 48…`): centres, then reach and bend.
const SPARK_CENTRES: [(f32, f32); 3] = [(166.0, 48.0), (222.0, 60.0), (216.0, 96.0)];
const SPARK_SHAPE: (f32, f32) = (8.0, 1.5);

/// Paths in viewBox units, mapped through `transform` as they are built, so they are tessellated
/// at the size they are drawn.
struct Painter<'a> {
    window: &'a mut Window,
}

impl Painter<'_> {
    fn fill(&mut self, builder: PathBuilder, colour: Hsla) {
        if colour.a <= 0.0 {
            return;
        }
        // These shapes are constants; lyon refusing one would only skip the part.
        if let Ok(path) = builder.build() {
            self.window.paint_path(path, colour);
        }
    }

    /// A rounded quad, which GPUI draws with an exact anti-aliased edge and no tessellation.
    fn rounded_quad(
        &mut self,
        origin: gpui::Point<Pixels>,
        size: (f32, f32),
        radius: f32,
        colour: Hsla,
    ) {
        if colour.a <= 0.0 {
            return;
        }
        let bounds = Bounds::new(origin, gpui::size(px(size.0), px(size.1)));
        self.window
            .paint_quad(gpui::fill(bounds, colour).corner_radii(px(radius)));
    }

    fn ellipse(&mut self, transform: Affine, centre: (f32, f32), radii: (f32, f32), colour: Hsla) {
        let (x, y) = centre;
        let (rx, ry) = radii;
        // Most of Melli is circles under a move, a turn or a uniform scale: no path needed.
        if (rx - ry).abs() < SHAPE_TOLERANCE
            && let Some(scale) = transform.circle_scale()
        {
            let radius = rx * scale;
            let middle = transform.apply(x, y);
            self.rounded_quad(
                middle - point(px(radius), px(radius)),
                (2.0 * radius, 2.0 * radius),
                radius,
                colour,
            );
            return;
        }
        let mut builder = PathBuilder::fill();
        trace_ellipse(&mut builder, transform, centre, radii);
        self.fill(builder, colour);
    }

    /// An ellipse's outline `width` units wide: the splashes.
    fn ellipse_outline(
        &mut self,
        transform: Affine,
        centre: (f32, f32),
        radii: (f32, f32),
        width: f32,
        colour: Hsla,
    ) {
        let mut builder = PathBuilder::stroke(px(width * transform.length_scale()));
        trace_ellipse(&mut builder, transform, centre, radii);
        self.fill(builder, colour);
    }

    fn circle(&mut self, transform: Affine, centre: (f32, f32), radius: f32, colour: Hsla) {
        self.ellipse(transform, centre, (radius, radius), colour);
    }

    /// A vertical pill (`rect` with `rx` half its width): the eyes.
    fn pill(&mut self, transform: Affine, origin: (f32, f32), size: (f32, f32), colour: Hsla) {
        let (x, y) = origin;
        let (width, height) = size;
        let radius = width / 2.0;
        // Upright and unsquashed (no blink, no heavy eyes): a rounded quad.
        if let Some(scale) = transform.upright_scale() {
            self.rounded_quad(
                transform.apply(x, y),
                (width * scale, height * scale),
                radius * scale,
                colour,
            );
            return;
        }
        let k = KAPPA * radius;
        let at = |px: f32, py: f32| transform.apply(px, py);
        let mut builder = PathBuilder::fill();
        builder.move_to(at(x, y + radius));
        builder.cubic_bezier_to(
            at(x + radius, y),
            at(x, y + radius - k),
            at(x + radius - k, y),
        );
        builder.cubic_bezier_to(
            at(x + width, y + radius),
            at(x + radius + k, y),
            at(x + width, y + radius - k),
        );
        builder.line_to(at(x + width, y + height - radius));
        builder.cubic_bezier_to(
            at(x + radius, y + height),
            at(x + width, y + height - radius + k),
            at(x + radius + k, y + height),
        );
        builder.cubic_bezier_to(
            at(x, y + height - radius),
            at(x + radius - k, y + height),
            at(x, y + height - radius + k),
        );
        builder.close();
        self.fill(builder, colour);
    }

    /// A stroked quadratic with round caps (`stroke-linecap: round`): lyon's stroke has butt caps,
    /// so each end gets a disc of the stroke's width. The discs overlap the stroke, so `colour`
    /// must be opaque: a fading eye passes its ink already blended over the cloud
    /// (`blended_over`), never a translucent one whose overlaps would show darker ends.
    fn opaque_quadratic_stroke(
        &mut self,
        transform: Affine,
        from: (f32, f32),
        control: (f32, f32),
        to: (f32, f32),
        colour: Hsla,
    ) {
        let mut builder = PathBuilder::stroke(px(STROKE_WIDTH * transform.length_scale()));
        builder.move_to(transform.apply(from.0, from.1));
        builder.curve_to(
            transform.apply(to.0, to.1),
            transform.apply(control.0, control.1),
        );
        self.fill(builder, colour);
        self.circle(transform, from, STROKE_WIDTH / 2.0, colour);
        self.circle(transform, to, STROKE_WIDTH / 2.0, colour);
    }

    /// A straight stroke with round caps, as one filled outline (a stadium), so it fades as a whole
    /// over whatever lies under it: the crossed-out bell's line.
    fn line_stroke(&mut self, transform: Affine, from: (f32, f32), to: (f32, f32), colour: Hsla) {
        let length = (to.0 - from.0).hypot(to.1 - from.1);
        if length <= f32::EPSILON {
            return;
        }
        let radius = STROKE_WIDTH / 2.0;
        // Along the line, and across it, both `radius` long.
        let along = (
            (to.0 - from.0) / length * radius,
            (to.1 - from.1) / length * radius,
        );
        let across = (-along.1, along.0);
        let k = KAPPA;
        let at = |(x, y): (f32, f32)| transform.apply(x, y);
        let offset =
            |(x, y): (f32, f32), (dx, dy): (f32, f32), scale: f32| (x + dx * scale, y + dy * scale);
        let mut builder = PathBuilder::fill();
        builder.move_to(at(offset(from, across, 1.0)));
        builder.line_to(at(offset(to, across, 1.0)));
        // The cap around `to`: from one side, round its tip, to the other side.
        let to_tip = offset(to, along, 1.0);
        builder.cubic_bezier_to(
            at(to_tip),
            at(offset(offset(to, across, 1.0), along, k)),
            at(offset(to_tip, across, k)),
        );
        builder.cubic_bezier_to(
            at(offset(to, across, -1.0)),
            at(offset(to_tip, across, -k)),
            at(offset(offset(to, across, -1.0), along, k)),
        );
        builder.line_to(at(offset(from, across, -1.0)));
        let from_tip = offset(from, along, -1.0);
        builder.cubic_bezier_to(
            at(from_tip),
            at(offset(offset(from, across, -1.0), along, -k)),
            at(offset(from_tip, across, -k)),
        );
        builder.cubic_bezier_to(
            at(offset(from, across, 1.0)),
            at(offset(from_tip, across, k)),
            at(offset(offset(from, across, 1.0), along, -k)),
        );
        builder.close();
        self.fill(builder, colour);
    }

    /// A drop: `M x 194 C x+4 200 x+7 204 x+7 207 A 7 7 0 0 1 x-7 207 C x-7 204 x-4 200 x 194 Z`.
    fn drop(&mut self, transform: Affine, x: f32, colour: Hsla) {
        let at = |px: f32, py: f32| transform.apply(px, py);
        let k = KAPPA * 7.0;
        let mut builder = PathBuilder::fill();
        builder.move_to(at(x, 194.0));
        builder.cubic_bezier_to(at(x + 7.0, 207.0), at(x + 4.0, 200.0), at(x + 7.0, 204.0));
        builder.cubic_bezier_to(at(x, 214.0), at(x + 7.0, 207.0 + k), at(x + k, 214.0));
        builder.cubic_bezier_to(at(x - 7.0, 207.0), at(x - k, 214.0), at(x - 7.0, 207.0 + k));
        builder.cubic_bezier_to(at(x, 194.0), at(x - 7.0, 204.0), at(x - 4.0, 200.0));
        builder.close();
        self.fill(builder, colour);
    }

    /// A four-pointed sparkle of quadratic sides: tips `reach` from `centre`, each side's control
    /// point `bend` from both axes.
    fn star(&mut self, transform: Affine, centre: (f32, f32), shape: (f32, f32), colour: Hsla) {
        let (x, y) = centre;
        let (reach, bend) = shape;
        let at = |px: f32, py: f32| transform.apply(px, py);
        let mut builder = PathBuilder::fill();
        builder.move_to(at(x, y - reach));
        builder.curve_to(at(x + reach, y), at(x + bend, y - bend));
        builder.curve_to(at(x, y + reach), at(x + bend, y + bend));
        builder.curve_to(at(x - reach, y), at(x - bend, y + bend));
        builder.curve_to(at(x, y - reach), at(x - bend, y - bend));
        builder.close();
        self.fill(builder, colour);
    }

    /// The small bell: `M176 76V62A16 16 0 0 1 208 62V76L214 82H170Z` and its clapper.
    fn bell(&mut self, transform: Affine, colour: Hsla) {
        let at = |px: f32, py: f32| transform.apply(px, py);
        let k = KAPPA * 16.0;
        let mut builder = PathBuilder::fill();
        builder.move_to(at(176.0, 76.0));
        builder.line_to(at(176.0, 62.0));
        builder.cubic_bezier_to(at(192.0, 46.0), at(176.0, 62.0 - k), at(192.0 - k, 46.0));
        builder.cubic_bezier_to(at(208.0, 62.0), at(192.0 + k, 46.0), at(208.0, 62.0 - k));
        builder.line_to(at(208.0, 76.0));
        builder.line_to(at(214.0, 82.0));
        builder.line_to(at(170.0, 82.0));
        builder.close();
        self.fill(builder, colour);
        self.circle(transform, (192.0, 88.0), 6.0, colour);
    }
}

/// An ellipse as four cubic quarters, mapped through `transform`.
fn trace_ellipse(
    builder: &mut PathBuilder,
    transform: Affine,
    centre: (f32, f32),
    radii: (f32, f32),
) {
    let (x, y) = centre;
    let (rx, ry) = radii;
    let (kx, ky) = (KAPPA * rx, KAPPA * ry);
    let at = |px: f32, py: f32| transform.apply(px, py);
    builder.move_to(at(x + rx, y));
    builder.cubic_bezier_to(at(x, y + ry), at(x + rx, y + ky), at(x + kx, y + ry));
    builder.cubic_bezier_to(at(x - rx, y), at(x - kx, y + ry), at(x - rx, y + ky));
    builder.cubic_bezier_to(at(x, y - ry), at(x - rx, y - ky), at(x - kx, y - ry));
    builder.cubic_bezier_to(at(x + rx, y), at(x + kx, y - ry), at(x + rx, y - ky));
    builder.close();
}

fn with_opacity(colour: Hsla, opacity: f32) -> Hsla {
    Hsla {
        a: colour.a * opacity.clamp(0.0, 1.0),
        ..colour
    }
}

/// `top` at `opacity` over the opaque `base`, as one opaque colour.
fn blended_over(base: Hsla, top: Hsla, opacity: f32) -> Hsla {
    let (base, top) = (base.to_rgb(), top.to_rgb());
    let opacity = (opacity * top.a).clamp(0.0, 1.0);
    Rgba {
        r: mix(base.r, top.r, opacity),
        g: mix(base.g, top.g, opacity),
        b: mix(base.b, top.b, opacity),
        a: base.a,
    }
    .into()
}

fn mix_colours(from: u32, to: u32, progress: f32) -> Hsla {
    let (from, to): (Rgba, Rgba) = (rgba(from), rgba(to));
    Rgba {
        r: mix(from.r, to.r, progress),
        g: mix(from.g, to.g, progress),
        b: mix(from.b, to.b, progress),
        a: mix(from.a, to.a, progress),
    }
    .into()
}

/// Melli's colours, read from the theme when it renders.
#[derive(Debug, Clone, Copy)]
struct MelliColours {
    shadow: Hsla,
    body: u32,
    body_overcast: u32,
    ink: Hsla,
    outline: Hsla,
    mark: Hsla,
    blush: Hsla,
}

/// Draws one frame inside `bounds`, in the order of the web's SVG.
fn paint_melli(
    frame: &MelliFrame,
    colours: &MelliColours,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let scale = f32::from(bounds.size.width) / VIEW_BOX;
    let view = Affine {
        a: scale,
        d: scale,
        ..Affine::IDENTITY
    }
    .then(Affine::translation(
        f32::from(bounds.origin.x),
        f32::from(bounds.origin.y),
    ));
    let (mut pose, loops) = (frame.pose, frame.loops);
    // The chime shows happy eyes and blush over any state.
    if frame.chime.is_some() {
        pose.eyes_opacity = 0.0;
        pose.sparkle_opacity = 0.0;
        pose.happy_eyes_opacity = 1.0;
        pose.blush_opacity = 1.0;
    }
    let pose = pose;
    let mut painter = Painter { window };

    painter.ellipse(
        loops.shadow.transform.about(SHADOW_CENTRE).then(view),
        SHADOW_CENTRE,
        (54.0, 7.0),
        with_opacity(colours.shadow, loops.shadow.opacity),
    );
    // Behind the cloud, so each drop falls out of it.
    paint_rain(&mut painter, view, &pose, &loops, colours.mark);

    // The host's pointer wraps the chime's hop, which wraps the state's own loop.
    let hop = frame.chime.map_or(Transform::NONE, |chime| chime.hop);
    let motion = loops
        .motion
        .about(CLOUD_BASE)
        .then(hop.about(CLOUD_BASE))
        .then(frame.react.about(CLOUD_BASE))
        .then(view);
    let body = mix_colours(colours.body, colours.body_overcast, pose.overcast);
    paint_cloud(&mut painter, motion, frame, colours.outline, body);

    let face = Affine::translation(
        pose.face_offset.0 + loops.look.0,
        pose.face_offset.1 + loops.look.1,
    )
    .then(motion);
    let blush = with_opacity(colours.blush, pose.blush_opacity);
    for x in [100.0, 156.0] {
        painter.ellipse(
            Affine::scale_about(loops.blush_scale.0, loops.blush_scale.1, x, 144.0).then(face),
            (x, 144.0),
            (10.0, 6.0),
            blush,
        );
    }
    // The pose squashes the eyes from their base; the blink from their middle.
    let eyes = Affine::scale_about(1.0, loops.blink_scale_y, 128.0, 124.0)
        .then(Affine::scale_about(1.0, frame.eyes_scale_y, 128.0, 136.0))
        .then(face);
    let eye_ink = with_opacity(colours.ink, pose.eyes_opacity);
    painter.pill(eyes, (110.0, 112.0), (12.0, 24.0), eye_ink);
    painter.pill(eyes, (134.0, 112.0), (12.0, 24.0), eye_ink);
    // The arc eyes lie wholly on the cloud: while they fade, their ink is blended over it.
    if pose.happy_eyes_opacity > 0.0 {
        let happy = blended_over(body, colours.ink, pose.happy_eyes_opacity);
        painter.opaque_quadratic_stroke(
            face,
            (109.0, 129.0),
            (116.0, 114.0),
            (123.0, 129.0),
            happy,
        );
        painter.opaque_quadratic_stroke(
            face,
            (133.0, 129.0),
            (140.0, 114.0),
            (147.0, 129.0),
            happy,
        );
    }
    if pose.closed_eyes_opacity > 0.0 {
        let closed = blended_over(body, colours.ink, pose.closed_eyes_opacity);
        painter.opaque_quadratic_stroke(
            face,
            (109.0, 124.0),
            (116.0, 132.0),
            (123.0, 124.0),
            closed,
        );
        painter.opaque_quadratic_stroke(
            face,
            (133.0, 124.0),
            (140.0, 132.0),
            (147.0, 124.0),
            closed,
        );
    }

    paint_marks(&mut painter, view, &pose, frame, colours);
}

/// The cloud: its outline, then its body, turning, each outer puff wobbling about its own centre.
fn paint_cloud(
    painter: &mut Painter<'_>,
    motion: Affine,
    frame: &MelliFrame,
    outline: Hsla,
    body: Hsla,
) {
    let puff = Affine::rotation_about(frame.puff_degrees, 128.0, 124.0).then(motion);
    // The core keeps still.
    let puff_maps: [Affine; 7] = std::array::from_fn(|index| {
        let (x, y, _) = PUFF_CIRCLES[index];
        let jelly = index
            .checked_sub(1)
            .map_or(1.0, |outer_index| frame.loops.jelly[outer_index]);
        Affine::scale_about(jelly, jelly, x, y).then(puff)
    });
    for ((x, y, radius), map) in PUFF_CIRCLES.into_iter().zip(puff_maps) {
        painter.circle(map, (x, y), radius + OUTLINE_WIDTH, outline);
    }
    for ((x, y, radius), map) in PUFF_CIRCLES.into_iter().zip(puff_maps) {
        painter.circle(map, (x, y), radius, body);
    }
}

/// The drops falling out of the cloud, then rippling where they land.
fn paint_rain(painter: &mut Painter<'_>, view: Affine, pose: &Pose, loops: &Loops, mark: Hsla) {
    for (x, drop) in DROP_CENTRES.into_iter().zip(loops.drops) {
        painter.drop(
            drop.transform.about((x, DROP_MIDDLE_Y)).then(view),
            x,
            with_opacity(mark, pose.drops_opacity * drop.opacity),
        );
    }
    for (x, splash) in DROP_CENTRES.into_iter().zip(loops.splashes) {
        painter.ellipse_outline(
            splash.transform.about((x, SPLASH_Y)).then(view),
            (x, SPLASH_Y),
            SPLASH_RADII,
            SPLASH_STROKE_WIDTH,
            with_opacity(mark, pose.drops_opacity * splash.opacity),
        );
    }
}

/// The marks drawn above the cloud, on the host's surface: dots, sparkles, the crossed-out bell.
fn paint_marks(
    painter: &mut Painter<'_>,
    view: Affine,
    pose: &Pose,
    frame: &MelliFrame,
    colours: &MelliColours,
) {
    let loops = frame.loops;
    for (x, dot) in DOT_CENTRES.into_iter().zip(loops.dots) {
        painter.circle(
            dot.transform.about((x, 44.0)).then(view),
            (x, 44.0),
            8.0,
            with_opacity(colours.mark, pose.dots_opacity * dot.opacity),
        );
    }
    // `M194 36Q197 55 216 58…` and `M58 34Q59.5 42.5 68 44…`.
    for ((centre, shape), star) in [((194.0, 58.0), (22.0, 3.0)), ((58.0, 44.0), (10.0, 1.5))]
        .into_iter()
        .zip(loops.stars)
    {
        painter.star(
            star.transform.about(centre).then(view),
            centre,
            shape,
            with_opacity(colours.mark, pose.sparkle_opacity * star.opacity),
        );
    }
    // Without round caps: the discs would overlap a translucent stroke and show darker ends.
    for ([from, control, to, middle], ring) in RING_ARCS.into_iter().zip(loops.rings) {
        let map = ring.transform.about(middle).then(view);
        let mut builder = PathBuilder::stroke(px(STROKE_WIDTH * map.length_scale()));
        builder.move_to(map.apply(from.0, from.1));
        builder.curve_to(map.apply(to.0, to.1), map.apply(control.0, control.1));
        painter.fill(
            builder,
            with_opacity(colours.mark, pose.rings_opacity * ring.opacity),
        );
    }
    // The chime's bell pops in and swings; Do not disturb's crossed-out one dozes, its line still.
    let (bell, bell_opacity) = frame
        .chime
        .map_or((loops.bell, pose.bell_opacity), |chime| {
            (chime.bell.transform, chime.bell.opacity)
        });
    painter.bell(
        bell.about(BELL_TOP).then(view),
        with_opacity(colours.mark, bell_opacity),
    );
    painter.line_stroke(
        view,
        (168.0, 44.0),
        (216.0, 92.0),
        with_opacity(colours.mark, pose.bell_opacity),
    );
    if let Some(chime) = frame.chime {
        for (centre, spark) in SPARK_CENTRES.into_iter().zip(chime.sparks) {
            painter.star(
                spark.transform.about(centre).then(view),
                centre,
                SPARK_SHAPE,
                with_opacity(colours.mark, spark.opacity),
            );
        }
    }
}

/// Melli at `size` (a length token: `component.auth-card.melli-size`, the rail item…).
///
/// ```ignore
/// Melli::new("home-melli", MelliState::for_home(..), COMPONENT_RAIL_ITEM_SIZE).marks_on_accent(is_lit)
/// ```
#[derive(Debug, IntoElement)]
pub struct Melli {
    id: ElementId,
    state: MelliState,
    size: f32,
    is_still: bool,
    is_covered: bool,
    are_marks_on_accent: bool,
    chimes: u64,
    pointer: Pointer,
}

impl Melli {
    /// `id` keeps its clock between frames: give each Melli on screen its own.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, state: MelliState, size: f32) -> Self {
        Self {
            id: id.into(),
            state,
            size,
            is_still: false,
            is_covered: false,
            are_marks_on_accent: false,
            chimes: 0,
            pointer: Pointer::default(),
        }
    }

    /// The host's button is under the pointer (Home): Melli pops up once, then stays risen with
    /// bright eyes.
    #[must_use]
    pub fn hovered(mut self, is_hovered: bool) -> Self {
        self.pointer.is_hovered = is_hovered;
        self
    }

    /// The host's button is held down under the pointer: Melli squashes flat, and pops again on
    /// release.
    #[must_use]
    pub fn pressed(mut self, is_pressed: bool) -> Self {
        self.pointer.is_pressed = is_pressed;
        self
    }

    /// Something for the reader arrived: each increase of `count` plays the chime once (a hop and
    /// a swinging bell); the count Melli first shows plays nothing.
    #[must_use]
    pub fn chime(mut self, count: u64) -> Self {
        self.chimes = count;
        self
    }

    /// The still pose of the state even when motion is allowed (the gallery); reduced motion
    /// always gets it.
    #[must_use]
    pub fn still(mut self, is_still: bool) -> Self {
        self.is_still = is_still;
        self
    }

    /// Something opaque covers Melli (the settings sheet, the media viewer): it rests on the frame
    /// it shows and asks for none, then plays on from there once uncovered.
    #[must_use]
    pub fn covered(mut self, is_covered: bool) -> Self {
        self.is_covered = is_covered;
        self
    }

    /// Marks in ink, for a host that puts Melli on apricot (Home hovered, focused or selected).
    #[must_use]
    pub fn marks_on_accent(mut self, are_on_accent: bool) -> Self {
        self.are_marks_on_accent = are_on_accent;
        self
    }
}

/// Melli's frame rates. Its motion is slow: the fastest steady part, the puffs' turn, moves their
/// edge about 46 units in 14 s. At the rail's 48 px that is under 4 px a second, so 15 frames
/// keep each step under 0.3 px; larger Melli (sign-in, empty states) get 30. A frame of the
/// window costs the same whatever it draws, so the rate is what Melli costs.
const FRAMES_PER_SECOND: u32 = 30;
const SMALL_FRAMES_PER_SECOND: u32 = 15;
const LARGEST_SMALL_SIZE: f32 = crate::theme::tokens::COMPONENT_RAIL_ITEM_SIZE;

fn frame_interval(size: f32) -> Duration {
    let frames_per_second = if size <= LARGEST_SMALL_SIZE {
        SMALL_FRAMES_PER_SECOND
    } else {
        FRAMES_PER_SECOND
    };
    Duration::from_secs(1) / frames_per_second
}

/// What a host asks of its Melli; a change redraws it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MelliLook {
    state: MelliState,
    size: f32,
    is_still: bool,
    is_covered: bool,
    are_marks_on_accent: bool,
    chimes: u64,
    pointer: Pointer,
}

/// One Melli as its own cached view, so its frames redraw it alone, not its host's other views.
struct MelliView {
    look: MelliLook,
    clock: MelliClock,
    /// When the frame after this one is due, on a steady cadence.
    next_frame_due: Option<Instant>,
    /// Melli's own time, which stands still while it rests and moves on by at most
    /// [`LONGEST_STEP`] a frame, so it plays on from where it stopped rather than jumping ahead.
    shown_at: Instant,
    /// When it was last drawn, on the executor's clock.
    drawn_at: Instant,
    /// Melli rests while its window is in the background and plays again when it comes back.
    _window_activation: Subscription,
}

/// The most Melli's time moves between two frames: a frame or two at the small rate, so a late
/// frame keeps the motion's pace and the first frame after a rest moves on as little.
const LONGEST_STEP: Duration = Duration::from_millis(150);

/// How long after the last scroll of the messages Melli waits before it plays again: longer than
/// the gap between two wheel notches or trackpad events.
const SCROLL_SETTLE: Duration = Duration::from_millis(250);

#[cfg(test)]
thread_local! {
    /// Melli frames drawn on this test's thread.
    static DRAWN_FRAMES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The time each Melli showed when it was last drawn.
    static LAST_SHOWN_AT: std::cell::RefCell<std::collections::HashMap<gpui::EntityId, Instant>> =
        std::cell::RefCell::default();
}

/// The clock every animated Melli shares: one timer, waking for the next Melli due. A Melli asks
/// again each time it is drawn; one that is no longer drawn (its window hidden or minimized,
/// which gets no frames, or the Melli gone) does not, and the timer stops by itself.
#[derive(Default)]
struct MelliTicker {
    /// Each Melli waiting for a frame, and when it is due.
    waiting: Vec<(WeakEntity<MelliView>, Instant)>,
    timer: Option<Task<()>>,
    /// The last scroll of the messages: Melli waits while they scroll (each of its frames
    /// rebuilds the views around it, in frames that already have the list to draw).
    messages_scrolled_at: Option<Instant>,
}

impl Global for MelliTicker {}

impl MelliTicker {
    /// Drops the frame `view` asked for, if any: a still or resting Melli has none to draw.
    fn forget(view: gpui::EntityId, cx: &mut App) {
        if cx.has_global::<Self>() {
            cx.global_mut::<Self>()
                .waiting
                .retain(|(waiting, _)| waiting.entity_id() != view);
        }
    }

    /// Asks for a frame of `view` at `due`.
    fn request_frame(view: WeakEntity<MelliView>, due: Instant, cx: &mut App) {
        let ticker = cx.default_global::<Self>();
        ticker
            .waiting
            .retain(|(waiting, _)| waiting.entity_id() != view.entity_id());
        ticker.waiting.push((view, due));
        if ticker.timer.is_some() {
            return;
        }
        let timer = cx.spawn(async move |cx| {
            loop {
                let next_due = cx.update(|cx| {
                    let ticker = cx.global_mut::<Self>();
                    let next_due = ticker.waiting.iter().map(|(_, due)| *due).min();
                    if next_due.is_none() {
                        ticker.timer = None;
                    }
                    next_due
                });
                let Some(next_due) = next_due else {
                    return;
                };
                let executor = cx.background_executor().clone();
                executor
                    .timer(next_due.saturating_duration_since(executor.now()))
                    .await;
                cx.update(|cx| {
                    let now = cx.background_executor().now();
                    let ticker = cx.global_mut::<Self>();
                    let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut ticker.waiting)
                        .into_iter()
                        .partition(|(_, due)| *due <= now);
                    ticker.waiting = later;
                    let scroll_settles_at = ticker
                        .messages_scrolled_at
                        .map(|scrolled_at| scrolled_at + SCROLL_SETTLE)
                        .filter(|settles_at| *settles_at > now);
                    if let Some(settles_at) = scroll_settles_at {
                        ticker
                            .waiting
                            .extend(due.into_iter().map(|(view, _)| (view, settles_at)));
                        return;
                    }
                    for (view, _) in due {
                        // A Melli dropped since it asked has nothing to draw.
                        let _ = view.update(cx, |_, cx| cx.notify());
                    }
                });
            }
        });
        cx.global_mut::<Self>().timer = Some(timer);
    }
}

/// The messages scrolled (wheel, trackpad, scroll bar, keys): every Melli waits until they settle.
pub fn rest_while_the_messages_scroll(cx: &mut App) {
    let now = cx.background_executor().now();
    cx.default_global::<MelliTicker>().messages_scrolled_at = Some(now);
}

impl Render for MelliView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme(cx);
        // Melli plays while Mellow is in front and Melli can be seen (the owner's choice of
        // 2026-12-09, §2.10), under reduced motion only with "Always animate" (User settings,
        // Accessibility); behind other windows, minimized or covered, it rests.
        let is_still =
            self.look.is_still || !crate::pictures::is_picture_animation_wanted(true, cx);
        let is_resting = self.look.is_covered || !window.is_window_active();
        // The executor's clock, which tests can drive.
        let now = cx.background_executor().now();
        if !is_resting {
            self.shown_at += now
                .saturating_duration_since(self.drawn_at)
                .min(LONGEST_STEP);
        }
        self.drawn_at = now;
        self.clock.is_resting = is_resting;
        let frame = self.clock.frame(
            self.look.state,
            self.look.chimes,
            self.look.pointer,
            self.shown_at,
            is_still,
        );
        if is_still || is_resting {
            MelliTicker::forget(cx.entity_id(), cx);
            self.next_frame_due = None;
        } else {
            // The chime and the pointer's pop are quick: they get the larger Melli's rate.
            let interval = if frame.is_quick {
                Duration::from_secs(1) / FRAMES_PER_SECOND
            } else {
                frame_interval(self.look.size)
            };
            // A steady cadence from the last due time, so late frames do not slow it down;
            // restarted after a pause rather than catching up.
            let due = self
                .next_frame_due
                .map(|due| due + interval)
                .filter(|due| *due > now)
                .unwrap_or(now + interval);
            self.next_frame_due = Some(due);
            MelliTicker::request_frame(cx.entity().downgrade(), due, cx);
        }
        #[cfg(test)]
        {
            DRAWN_FRAMES.with(|frames| frames.set(frames.get() + 1));
            let id = cx.entity_id();
            LAST_SHOWN_AT.with(|shown_at| shown_at.borrow_mut().insert(id, self.shown_at));
        }
        let colours = MelliColours {
            shadow: crate::theme::color(tokens.color_mascot_shadow),
            body: tokens.color_mascot_body,
            body_overcast: tokens.color_mascot_body_overcast,
            ink: crate::theme::color(tokens.color_mascot_ink),
            outline: crate::theme::color(tokens.color_mascot_outline),
            mark: crate::theme::color(if self.look.are_marks_on_accent {
                tokens.color_mascot_ink
            } else {
                tokens.color_mascot_mark
            }),
            blush: crate::theme::color(tokens.color_mascot_blush),
        };
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| paint_melli(&frame, &colours, bounds, window),
        )
        .size_full()
    }
}

impl RenderOnce for Melli {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        use gpui::ParentElement as _;
        let look = MelliLook {
            state: self.state,
            size: self.size,
            is_still: self.is_still,
            is_covered: self.is_covered,
            are_marks_on_accent: self.are_marks_on_accent,
            chimes: self.chimes,
            pointer: Pointer {
                // A press counts only under the pointer, as a button's `:active` with `:hover`.
                is_pressed: self.pointer.is_hovered && self.pointer.is_pressed,
                ..self.pointer
            },
        };
        let now = cx.background_executor().now();
        let view = window.use_keyed_state(self.id, cx, move |window, cx| MelliView {
            look,
            clock: MelliClock::new(look.state, now),
            next_frame_due: None,
            shown_at: now,
            drawn_at: now,
            _window_activation: cx.observe_window_activation(window, |_, _, cx| cx.notify()),
        });
        let has_look_changed = view.update(cx, |view, _| {
            let has_changed = view.look != look;
            view.look = look;
            has_changed
        });
        if has_look_changed {
            // Drawn in this frame: a view notified while its host draws would only be drawn at
            // the window's next frame, which a resting Melli does not ask for.
            return gpui::div()
                .flex_none()
                .size(length(self.size))
                .child(view)
                .into_any_element();
        }
        // Theme changes refresh the whole window, which redraws cached views too.
        view.cached(
            StyleRefinement::default()
                .flex_none()
                .size(length(self.size)),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui::ParentElement as _;

    use super::*;

    fn close(left: f32, right: f32) -> bool {
        (left - right).abs() < 1e-3
    }

    fn away() -> Pointer {
        Pointer::default()
    }

    #[test]
    fn every_loop_starts_where_it_ends() {
        for state in MelliState::ALL {
            let start = Loops::at(state, Duration::ZERO, Duration::ZERO);
            assert!(close(start.blink_scale_y, 1.0), "{}", state.name());
            assert!(
                start
                    .jelly
                    .iter()
                    .all(|jelly| (1.0..=1.045).contains(jelly))
            );
        }
        // The float rests squashed on its cushion of air; the other states start untouched.
        let idle = Loops::at(MelliState::Idle, Duration::ZERO, Duration::ZERO);
        assert_eq!(idle.motion, Transform::scale(1.025, 0.975));
        for state in [
            MelliState::Notification,
            MelliState::DoNotDisturb,
            MelliState::IncomingCall,
        ] {
            let start = Loops::at(state, Duration::ZERO, Duration::ZERO);
            assert_eq!(start.motion, Transform::NONE, "{}", state.name());
        }
    }

    #[test]
    fn idle_floats_nine_units_at_half_its_loop() {
        let half = Duration::from_millis(COMPONENT_MELLI_FLOAT_DURATION.0 / 2);
        let loops = Loops::at(MelliState::Idle, half, Duration::ZERO);
        assert!(close(loops.motion.offset.1, -9.0));
        assert!(close(loops.motion.scale.1, 1.015));
        assert!(close(loops.shadow.transform.scale.0, 0.8));
        assert!(close(loops.shadow.opacity, 0.65));
    }

    #[test]
    fn each_puff_wobbles_a_sixth_of_a_loop_after_the_previous() {
        let half = Duration::from_millis(JELLY_DURATION.0 / 2);
        let loops = Loops::at(MelliState::Idle, Duration::ZERO, half);
        assert!(close(loops.jelly[0], 1.045));
        // 400 ms ahead: a sixth past its peak.
        assert!(loops.jelly[1] > 1.0 && loops.jelly[1] < 1.045);
    }

    #[test]
    fn every_loop_is_the_same_after_a_month_of_periods() {
        // A common multiple of every loop's duration (float, blink, wait, rain and the sag at
        // twice it, hop, sleep, ring, jelly, glance).
        let common_period_ms: u64 = 23_184_000;
        for duration in [
            COMPONENT_MELLI_FLOAT_DURATION,
            COMPONENT_MELLI_BLINK_DURATION,
            COMPONENT_MELLI_WAIT_DURATION,
            COMPONENT_MELLI_RAIN_DURATION,
            Delay(COMPONENT_MELLI_RAIN_DURATION.0 * 2),
            COMPONENT_MELLI_HOP_DURATION,
            COMPONENT_MELLI_SLEEP_DURATION,
            COMPONENT_MELLI_RING_DURATION,
            JELLY_DURATION,
            GLANCE_DURATION,
        ] {
            assert_eq!(common_period_ms % duration.0, 0);
        }
        for state in MelliState::ALL {
            for early_ms in [700, 1_234, 2_999, 6_100] {
                let early = Duration::from_millis(early_ms);
                // About 27 days.
                let month_later = Duration::from_millis(early_ms + common_period_ms * 100);
                assert_eq!(
                    Loops::at(state, early, early),
                    Loops::at(state, month_later, month_later),
                    "{} drifts",
                    state.name()
                );
            }
        }
    }

    #[test]
    fn the_eyes_glance_left_then_right() {
        let at = |fraction: f32| {
            let elapsed = Duration::from_millis(GLANCE_DURATION.0).mul_f32(fraction);
            Loops::at(MelliState::Idle, Duration::ZERO, elapsed).look
        };
        assert_eq!(at(0.0), (0.0, 0.0));
        assert!(close(at(0.68).0, -6.0));
        assert!(close(at(0.8).0, 6.0) && close(at(0.8).1, -1.0));
        let lost = Loops::at(
            MelliState::ConnectionLost,
            Duration::ZERO,
            Duration::from_millis(6_120),
        );
        assert_eq!(lost.look, (0.0, 3.0), "a lost connection looks down, still");
    }

    #[test]
    fn connecting_dots_pop_up_in_turn() {
        let wait = COMPONENT_MELLI_WAIT_DURATION.0;
        // The first dot peaks at 16 % of its loop, while the third has not started yet.
        let loops = Loops::at(
            MelliState::Connecting,
            Duration::from_millis(wait * 16 / 100),
            Duration::ZERO,
        );
        assert!(close(loops.dots[0].transform.offset.1, -9.0));
        assert!(close(loops.dots[0].transform.scale.0, 1.28));
        assert!(close(loops.dots[0].opacity, 1.0));
        assert_eq!(loops.dots[2], Part::REST, "a delayed dot shows its rest");
    }

    #[test]
    fn drops_stretch_then_splash() {
        let rain = COMPONENT_MELLI_RAIN_DURATION.0;
        let landing = Loops::at(
            MelliState::ConnectionLost,
            Duration::from_millis(rain * 88 / 100),
            Duration::ZERO,
        );
        assert!(close(landing.splashes[0].opacity, 0.9));
        assert!(close(landing.splashes[0].transform.scale.0, 0.7));
        let falling = Loops::at(
            MelliState::ConnectionLost,
            Duration::from_millis(rain * 78 / 100),
            Duration::ZERO,
        );
        assert!(close(falling.drops[0].transform.scale.1, 1.35));
        assert!(close(falling.splashes[0].opacity, 0.0));
        assert!(
            close(falling.shadow.transform.scale.0, 1.06),
            "a wide still shadow"
        );
    }

    #[test]
    fn the_phone_rocks_and_its_rings_ripple_out() {
        let ring = COMPONENT_MELLI_RING_DURATION.0;
        let rocked = Loops::at(
            MelliState::IncomingCall,
            Duration::from_millis(ring * 7 / 100),
            Duration::ZERO,
        );
        assert!(close(rocked.motion.degrees, -11.0));
        assert!(close(rocked.motion.offset.1, -8.0));
        assert_eq!(
            rocked.rings[1],
            Part::REST,
            "the outer arc starts 120 ms later"
        );
        let gone = Loops::at(
            MelliState::IncomingCall,
            Duration::from_millis(ring * 60 / 100),
            Duration::ZERO,
        );
        assert!(
            close(gone.rings[0].transform.offset.0, -10.0),
            "left goes left"
        );
        assert!(
            close(gone.rings[2].transform.offset.0, 10.0),
            "right goes right"
        );
        assert!(close(gone.rings[0].opacity, 0.0));
    }

    #[test]
    fn each_new_alert_plays_one_chime_that_does_not_restart() {
        let start = Instant::now();
        let mut clock = MelliClock::new(MelliState::Idle, start);
        // The count Melli first shows plays nothing.
        assert!(
            clock
                .frame(MelliState::Idle, 3, away(), start, false)
                .chime
                .is_none()
        );
        let chime = Duration::from_millis(COMPONENT_MELLI_CHIME_DURATION.0);
        let rang = start + Duration::from_secs(1);
        let first = clock.frame(MelliState::Idle, 4, away(), rang, false);
        assert_eq!(first.chime, Some(Chime::at(0.0)));
        assert!(first.is_quick, "the chime plays at the larger rate");
        assert!(
            close(first.pose.happy_eyes_opacity, 0.0),
            "the pose is the state's"
        );
        // Another alert halfway through keeps the chime going from where it was.
        let halfway = clock.frame(MelliState::Idle, 5, away(), rang + chime / 2, false);
        assert_eq!(halfway.chime, Some(Chime::at(0.5)));
        assert_eq!(
            halfway.loops.shadow,
            Chime::at(0.5).shadow,
            "the chime takes over the shadow"
        );
        assert!(
            clock
                .frame(MelliState::Idle, 5, away(), rang + chime, false)
                .chime
                .is_none()
        );
        // A still Melli never chimes.
        assert!(
            clock
                .frame(MelliState::Idle, 6, away(), rang + chime * 2, true)
                .chime
                .is_none()
        );
    }

    #[test]
    fn the_chime_hops_swings_and_lands_at_rest() {
        let start = Chime::at(0.0);
        assert_eq!(start.hop, Transform::NONE);
        assert!(close(start.bell.opacity, 0.0) && close(start.bell.transform.scale.0, 0.3));
        let top = Chime::at(0.3);
        assert!(close(top.hop.offset.1, -25.0));
        assert!(
            close(Chime::at(0.1).bell.transform.scale.0, 1.25),
            "the bell pops"
        );
        assert!(close(Chime::at(0.26).bell.transform.degrees, -24.0));
        // The sparks burst 60 ms apart.
        let burst = Chime::at(0.24);
        assert!(close(burst.sparks[0].opacity, 1.0));
        assert!(burst.sparks[1].opacity < 1.0 && burst.sparks[2].opacity < burst.sparks[1].opacity);
        let end = Chime::at(1.0);
        assert_eq!(end.hop, Transform::NONE);
        assert!(close(end.shadow.transform.scale.0, 1.0) && close(end.shadow.opacity, 1.0));
        assert!(close(end.bell.opacity, 0.0));
        assert!(end.sparks.iter().all(|spark| close(spark.opacity, 0.0)));
    }

    #[test]
    fn the_pointer_pops_melli_up_and_a_press_squashes_it() {
        let start = Instant::now();
        let mut clock = MelliClock::new(MelliState::Idle, start);
        let hovered = Pointer {
            is_hovered: true,
            is_pressed: false,
        };
        let pressed = Pointer {
            is_hovered: true,
            is_pressed: true,
        };
        let arrived = clock.frame(MelliState::Idle, 0, hovered, start, false);
        assert_eq!(arrived.react, Transform::NONE, "the pop starts from rest");
        assert!(arrived.is_quick);
        assert!(close(arrived.eyes_scale_y, 1.0), "the eyes spring open");
        let pop = |fraction: f32| HOVER_POP_DURATION.mul_f32(fraction);
        let popped = clock.frame(MelliState::Idle, 0, hovered, start + pop(0.46), false);
        assert!(close(popped.react.offset.1, -9.0));
        let held = clock.frame(MelliState::Idle, 0, hovered, start + pop(1.0), false);
        assert_eq!(held.react, HOVERED_REACT);
        assert!(!held.is_quick, "settled: the small rate again");
        assert!(close(held.eyes_scale_y, 1.14));

        let down = start + Duration::from_secs(2);
        assert_eq!(
            clock.frame(MelliState::Idle, 0, pressed, down, false).react,
            HOVERED_REACT,
            "the press springs from where Melli is"
        );
        let squashed = clock.frame(MelliState::Idle, 0, pressed, down + PRESS_DURATION, false);
        assert_eq!(squashed.react, PRESSED_REACT);
        // A release under the pointer pops again.
        let up = down + Duration::from_secs(1);
        let released = clock.frame(MelliState::Idle, 0, hovered, up, false);
        assert_eq!(released.react, Transform::NONE);
        let left = up + Duration::from_secs(1);
        clock.frame(MelliState::Idle, 0, away(), left, false);
        let mid_spring = clock.frame(
            MelliState::Idle,
            0,
            away(),
            left + REACT_DURATION / 2,
            false,
        );
        assert!(
            mid_spring.react.offset.1 > 0.0,
            "the spring overshoots below rest on the way down"
        );
        let gone = clock.frame(MelliState::Idle, 0, away(), left + REACT_DURATION, false);
        assert_eq!(gone.react, Transform::NONE);
        assert!(close(gone.eyes_scale_y, 1.0));

        // A still Melli does not answer the pointer.
        let still = clock.frame(
            MelliState::Idle,
            0,
            pressed,
            left + Duration::from_secs(1),
            true,
        );
        assert_eq!(still.react, Transform::NONE);
        assert!(close(still.eyes_scale_y, 1.0));
    }

    #[test]
    fn a_state_change_eases_the_pose_and_a_still_melli_jumps() {
        let start = Instant::now();
        let mut clock = MelliClock::new(MelliState::Idle, start);
        let changed = start + Duration::from_secs(5);
        let first = clock.frame(MelliState::ConnectionLost, 0, away(), changed, false);
        assert!(
            close(first.pose.overcast, 0.0),
            "the change starts from the shown pose"
        );
        assert!(close(first.eyes_scale_y, 1.0), "the eyes spring from open");
        let halfway = clock.frame(
            MelliState::ConnectionLost,
            0,
            away(),
            changed + Duration::from_millis(COMPONENT_MELLI_STATE_CHANGE_DURATION.0 / 2),
            false,
        );
        assert!(halfway.pose.overcast > 0.0 && halfway.pose.overcast < 1.0);
        let done = clock.frame(
            MelliState::ConnectionLost,
            0,
            away(),
            changed + Duration::from_secs(1),
            false,
        );
        assert_eq!(done.pose, MelliState::ConnectionLost.pose());
        assert!(close(done.eyes_scale_y, 0.45));

        let mut still = MelliClock::new(MelliState::Idle, start);
        let frame = still.frame(MelliState::Connecting, 0, away(), changed, true);
        assert_eq!(frame.pose, MelliState::Connecting.pose());
        assert_eq!(frame.loops, Loops::REST);
    }

    #[test]
    fn the_puffs_keep_their_angle_while_the_connection_is_lost() {
        let start = Instant::now();
        let mut clock = MelliClock::new(MelliState::Idle, start);
        let quarter = Duration::from_millis(COMPONENT_MELLI_PUFF_SPIN_DURATION.0 / 4);
        let lost = clock.frame(
            MelliState::ConnectionLost,
            0,
            away(),
            start + quarter,
            false,
        );
        assert!(close(lost.puff_degrees, 90.0));
        let later = clock.frame(
            MelliState::ConnectionLost,
            0,
            away(),
            start + quarter * 3,
            false,
        );
        assert!(close(later.puff_degrees, 90.0), "paused");
        assert_eq!(later.loops.jelly, lost.loops.jelly, "the wobble pauses too");
        let back = clock.frame(MelliState::Idle, 0, away(), start + quarter * 3, false);
        assert!(
            close(back.puff_degrees, 90.0),
            "resumes from where it stopped"
        );
        let turned = clock.frame(MelliState::Idle, 0, away(), start + quarter * 4, false);
        assert!(close(turned.puff_degrees, 180.0));
    }

    #[test]
    fn the_home_button_shows_connection_trouble_first() {
        use ConnectionStatus::{Connected, Connecting, Reconnecting};
        assert_eq!(
            MelliState::for_home(Reconnecting, true, false, true),
            MelliState::ConnectionLost
        );
        assert_eq!(
            MelliState::for_home(Connecting, false, false, true),
            MelliState::Connecting
        );
        assert_eq!(
            MelliState::for_home(Connected, true, false, true),
            MelliState::DoNotDisturb,
            "quiet even with unread messages"
        );
        assert_eq!(
            MelliState::for_home(Connected, false, false, true),
            MelliState::Notification
        );
        assert_eq!(
            MelliState::for_home(Connected, false, false, false),
            MelliState::Idle
        );
        assert_eq!(
            MelliState::for_home(Connected, false, true, true),
            MelliState::IncomingCall,
            "a call rings before unread messages"
        );
        assert_eq!(
            MelliState::for_home(Connected, true, true, true),
            MelliState::DoNotDisturb,
            "quiet even while a call rings"
        );
    }

    #[derive(Default)]
    struct MelliHost {
        is_covered: bool,
    }

    impl Render for MelliHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
                .size_full()
                .child(
                    Melli::new(
                        "rail-melli",
                        MelliState::Idle,
                        crate::theme::tokens::COMPONENT_RAIL_ITEM_SIZE,
                    )
                    .covered(self.is_covered),
                )
                .child(
                    Melli::new(
                        "sign-in-melli",
                        MelliState::Connecting,
                        crate::theme::tokens::COMPONENT_AUTH_CARD_MELLI_SIZE,
                    )
                    .covered(self.is_covered),
                )
        }
    }

    /// Two Melli in a window in front, as Mellow in the foreground.
    fn melli_in_front(
        cx: &mut gpui::TestAppContext,
    ) -> (gpui::Entity<MelliHost>, &mut gpui::VisualTestContext) {
        cx.update(|cx| {
            cx.set_global(crate::theme::ActiveTheme::for_appearance(
                gpui::WindowAppearance::Dark,
            ));
        });
        let (host, cx) = cx.add_window_view(|_, _| MelliHost::default());
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        (host, cx)
    }

    fn last_shown_at() -> std::collections::HashMap<gpui::EntityId, Instant> {
        LAST_SHOWN_AT.with(|shown_at| shown_at.borrow().clone())
    }

    /// Each Melli's time moved on by at most one step since `before`: it played on from the same
    /// frame.
    fn assert_played_on_from(before: &std::collections::HashMap<gpui::EntityId, Instant>) {
        let after = last_shown_at();
        assert_eq!(after.len(), before.len());
        for (id, rested_at) in before {
            let moved = after[id].saturating_duration_since(*rested_at);
            assert!(
                moved <= LONGEST_STEP,
                "Melli jumped {moved:?} ahead after its rest"
            );
        }
    }

    fn drawn_frames() -> u32 {
        DRAWN_FRAMES.with(std::cell::Cell::get)
    }

    /// Runs the fake clock for exactly one second, in steps finer than any frame.
    fn run_one_second(cx: &mut gpui::VisualTestContext) {
        const STEP: Duration = Duration::from_millis(5);
        for _ in 0..(Duration::from_secs(1).as_millis() / STEP.as_millis()) {
            cx.executor().advance_clock(STEP);
            cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn melli_rests_while_its_window_is_in_the_background(cx: &mut gpui::TestAppContext) {
        let (_, cx) = melli_in_front(cx);
        run_one_second(cx);
        cx.deactivate_window();
        let rested_at = last_shown_at();
        let resting = drawn_frames();
        for _ in 0..5 {
            run_one_second(cx);
        }
        assert_eq!(drawn_frames() - resting, 0, "no frame behind other windows");
        assert!(
            cx.update(|_, cx| cx.global::<MelliTicker>().timer.is_none()),
            "the timer stops by itself"
        );

        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        assert_played_on_from(&rested_at);
        let back = drawn_frames();
        run_one_second(cx);
        assert_eq!(
            drawn_frames() - back,
            SMALL_FRAMES_PER_SECOND + FRAMES_PER_SECOND,
            "both play again at their rates"
        );
    }

    #[gpui::test]
    fn melli_rests_while_covered(cx: &mut gpui::TestAppContext) {
        let (host, cx) = melli_in_front(cx);
        run_one_second(cx);
        host.update(cx, |host, cx| {
            host.is_covered = true;
            cx.notify();
        });
        // Each Melli draws its last frame again as it rests.
        run_one_second(cx);
        let rested_at = last_shown_at();
        let resting = drawn_frames();
        for _ in 0..3 {
            run_one_second(cx);
        }
        assert_eq!(drawn_frames() - resting, 0, "no frame under the sheet");

        host.update(cx, |host, cx| {
            host.is_covered = false;
            cx.notify();
        });
        cx.run_until_parked();
        assert_played_on_from(&rested_at);
        let back = drawn_frames();
        run_one_second(cx);
        assert_eq!(
            drawn_frames() - back,
            SMALL_FRAMES_PER_SECOND + FRAMES_PER_SECOND
        );
    }

    #[gpui::test]
    fn melli_waits_while_the_messages_scroll(cx: &mut gpui::TestAppContext) {
        let (_, cx) = melli_in_front(cx);
        run_one_second(cx);
        let scrolling = drawn_frames();
        // Two seconds of wheel notches, 50 ms apart.
        for _ in 0..40 {
            cx.update(|_, cx| rest_while_the_messages_scroll(cx));
            cx.executor().advance_clock(Duration::from_millis(50));
            cx.run_until_parked();
        }
        assert_eq!(drawn_frames() - scrolling, 0, "no frame while they scroll");
        let rested_at = last_shown_at();
        let settled = drawn_frames();
        for _ in 0..200 {
            if drawn_frames() != settled {
                break;
            }
            cx.executor().advance_clock(Duration::from_millis(5));
            cx.run_until_parked();
        }
        assert_ne!(
            drawn_frames(),
            settled,
            "Melli resumes within a second of the scroll"
        );
        assert_played_on_from(&rested_at);
        let back = drawn_frames();
        run_one_second(cx);
        assert!(
            drawn_frames() - back >= SMALL_FRAMES_PER_SECOND + FRAMES_PER_SECOND - 1,
            "both play again once the messages settle"
        );
    }

    #[gpui::test]
    fn one_timer_draws_each_melli_at_its_rate_and_stops_when_still(cx: &mut gpui::TestAppContext) {
        let (host, cx) = melli_in_front(cx);
        let before = drawn_frames();
        run_one_second(cx);
        assert_eq!(
            drawn_frames() - before,
            SMALL_FRAMES_PER_SECOND + FRAMES_PER_SECOND,
            "the rail's Melli at its small rate, the sign-in one at the full rate"
        );

        cx.update(|_, cx| cx.set_reduce_motion(true));
        host.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let still = drawn_frames();
        run_one_second(cx);
        assert!(
            drawn_frames() - still <= 2,
            "a still Melli asks for no frame: at most the ones already due"
        );
        assert!(
            cx.update(|_, cx| cx.global::<MelliTicker>().timer.is_none()),
            "the timer stops by itself"
        );

        // "Always animate" wins over the system's reduced motion.
        cx.update(|_, cx| {
            crate::preferences::change_preferences(cx, |preferences| {
                preferences.picture_animation = crate::preferences::PictureAnimationChoice::Always;
            });
            // As `start` does when the choice changes.
            cx.refresh_windows();
        });
        cx.run_until_parked();
        let always = drawn_frames();
        run_one_second(cx);
        assert_eq!(
            drawn_frames() - always,
            SMALL_FRAMES_PER_SECOND + FRAMES_PER_SECOND,
            "Melli plays again under reduced motion"
        );
    }

    #[test]
    fn transforms_compose_in_css_order() {
        let pivot = Affine::scale_about(2.0, 2.0, 10.0, 10.0);
        let mapped = pivot.apply(10.0, 10.0);
        assert!(close(f32::from(mapped.x), 10.0), "the origin stays put");
        let turned = Affine::rotation_about(90.0, 0.0, 0.0).apply(1.0, 0.0);
        assert!(close(f32::from(turned.x), 0.0) && close(f32::from(turned.y), 1.0));
        let moved = Affine::translation(5.0, 0.0)
            .then(Affine::scale_about(2.0, 2.0, 0.0, 0.0))
            .apply(1.0, 0.0);
        assert!(close(f32::from(moved.x), 12.0));
    }

    #[test]
    fn circles_become_quads_only_while_they_stay_round() {
        let turned = Affine::rotation_about(30.0, 128.0, 124.0)
            .then(Affine::scale_about(0.5, 0.5, 0.0, 0.0));
        assert!(turned.circle_scale().is_some_and(|scale| close(scale, 0.5)));
        assert_eq!(turned.upright_scale(), None, "a turned pill is a path");
        let squashed = Affine::scale_about(1.02, 0.98, 128.0, 200.0);
        assert_eq!(squashed.circle_scale(), None);
        assert_eq!(squashed.upright_scale(), None);
        assert_eq!(
            Affine::translation(3.0, -5.0).upright_scale(),
            Some(1.0),
            "a moved pill is a quad"
        );
    }
}
