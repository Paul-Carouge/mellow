//! The composer's toolbar bubble (DESIGN.md §5.5, owner's mockup of 2026-12-08), as the web's
//! `composer-outline.ts` and `composer-hop.ts`. While the message spans one line the buttons sit
//! on the bar's row; from two lines they leave it for a bubble rising from the bar's top edge near
//! its end, with a rounded top and two hollow shoulders, and the text takes the whole width. One
//! outline draws the bar and the bubble: the fill, the lip and the focus ring all follow it.
//!
//! Lengths here are token pixels; the caller multiplies them by `token_pixel_scale` to paint.

use gpui::{PathBuilder, Pixels, Point, point, px};
use gpui_base::motion::Easing;

use crate::theme::tokens::{
    COMPONENT_BUTTON_LIP_HEIGHT, COMPONENT_COMPOSER_BUBBLE_FILLET, COMPONENT_COMPOSER_BUBBLE_INSET,
    COMPONENT_COMPOSER_BUBBLE_OVERLAP, COMPONENT_COMPOSER_BUBBLE_PADDING,
    COMPONENT_COMPOSER_BUBBLE_START_SHARE, COMPONENT_COMPOSER_BUTTON_SIZE,
    COMPONENT_COMPOSER_HOP_DELAY, COMPONENT_COMPOSER_HOP_DURATION, COMPONENT_COMPOSER_HOP_EASING,
    COMPONENT_COMPOSER_HOP_LAND_X, COMPONENT_COMPOSER_HOP_LAND_Y, COMPONENT_COMPOSER_HOP_LIFT_DOWN,
    COMPONENT_COMPOSER_HOP_LIFT_UP, COMPONENT_COMPOSER_HOP_REDUCED_DURATION,
    COMPONENT_COMPOSER_HOP_SETTLE_X, COMPONENT_COMPOSER_HOP_SETTLE_Y,
    COMPONENT_COMPOSER_HOP_SQUASH_X, COMPONENT_COMPOSER_HOP_SQUASH_Y,
    COMPONENT_COMPOSER_HOP_STAGGER, COMPONENT_COMPOSER_HOP_STRETCH_X,
    COMPONENT_COMPOSER_HOP_STRETCH_Y, COMPONENT_COMPOSER_RADIUS,
    COMPONENT_COMPOSER_RADIUS_MULTILINE, COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_MARGIN,
    COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_WIDTH, SPACE_2XS,
};

/// A button that moves between the row and the bubble, in toolbar order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool {
    Attach,
    Gif,
    Emoji,
    Send,
}

/// From one button's start to the next one's.
pub(super) const TOOL_STEP: f32 = COMPONENT_COMPOSER_BUTTON_SIZE + SPACE_2XS;
/// The toolbar's last button ends this far from the bar's end.
pub(super) const TOOLBAR_END: f32 =
    COMPONENT_COMPOSER_BUBBLE_INSET + COMPONENT_COMPOSER_BUBBLE_PADDING;
/// The toolbar's buttons' top, from the bar's top edge (above it): the send button's lip ends in
/// the bubble's padding, `bubble.overlap` down into the bar.
pub(super) const TOOLBAR_TOP: f32 = COMPONENT_COMPOSER_BUBBLE_OVERLAP
    - COMPONENT_COMPOSER_BUBBLE_PADDING
    - COMPONENT_COMPOSER_BUTTON_SIZE
    - COMPONENT_BUTTON_LIP_HEIGHT;
/// How far the grown bubble's top stands above the bar's top edge.
pub(super) const BUBBLE_RISE: f32 = COMPONENT_COMPOSER_BUBBLE_PADDING - TOOLBAR_TOP;
/// The dotted rule between the attach button and the others takes this much more room.
pub(super) const RULE_ROOM: f32 = 2.0 * COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_MARGIN
    + COMPONENT_COMPOSER_TOOLBAR_SEPARATOR_WIDTH
    + SPACE_2XS;

/// The bubble at its full size (x from the bar's start, y down from its top edge).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BubbleSize {
    pub end: f32,
    pub width: f32,
    pub rise: f32,
    pub fillet: f32,
    /// Its top corners' radius at most: half the bubble's own height.
    pub top_radius: f32,
    /// Its width as it starts to grow, as a share of `width`.
    pub start_share: f32,
}

/// The bubble's edges at a progress of its spring (0 gone, 1 grown; a bounce passes 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BubbleShape {
    pub start: f32,
    pub end: f32,
    pub rise: f32,
    pub fillet: f32,
    pub top_radius: f32,
}

/// Below this rise the bubble is not drawn.
const SHOWN_RISE: f32 = 0.5;

/// The bubble at `progress`, or `None` while it is too low to draw.
pub(super) fn bubble_at_progress(size: BubbleSize, progress: f32) -> Option<BubbleShape> {
    let rise = size.rise * progress.max(0.0);
    if rise < SHOWN_RISE {
        return None;
    }
    let grown = progress.clamp(0.0, 1.0);
    let start = size.end - size.width * (size.start_share + (1.0 - size.start_share) * grown);
    // Never taller than the rise allows: the shoulders and the top's corners share it.
    let fillet = (size.fillet * grown).min(rise / 2.0);
    let top_radius = size
        .top_radius
        .min((size.end - start) / 2.0)
        .min(rise - fillet)
        .max(0.0);
    Some(BubbleShape {
        start,
        end: size.end,
        rise,
        fillet,
        top_radius,
    })
}

/// The bar's corner radius at `progress`: calmer as the bubble grows.
pub(super) fn bar_radius_at_progress(progress: f32) -> f32 {
    let grown = progress.clamp(0.0, 1.0);
    COMPONENT_COMPOSER_RADIUS
        + (COMPONENT_COMPOSER_RADIUS_MULTILINE - COMPONENT_COMPOSER_RADIUS) * grown
}

/// The rule's room when `tool` is the attach button, which it follows.
fn rule_room_after(tool: Tool) -> f32 {
    if tool == Tool::Attach { RULE_ROOM } else { 0.0 }
}

/// How far `tool`'s right edge stands from the bar's end in the bubble.
pub(super) fn toolbar_right(tool: Tool, tools: &[Tool]) -> f32 {
    let mut right = TOOLBAR_END;
    for &later in tools.iter().rev() {
        if later == tool {
            break;
        }
        right += TOOL_STEP;
    }
    right + rule_room_after(tool)
}

/// `tool`'s top-left corner in the bubble, in a bar `width` wide.
pub(super) fn bubble_place(tool: Tool, tools: &[Tool], width: f32) -> (f32, f32) {
    (
        width - toolbar_right(tool, tools) - COMPONENT_COMPOSER_BUTTON_SIZE,
        TOOLBAR_TOP,
    )
}

/// `tool`'s top-left corner on the row, in a bar `width` wide whose row starts at `row_top`:
/// the attach button at its start, the others at its end, `inset` from its edges.
pub(super) fn row_place(
    tool: Tool,
    tools: &[Tool],
    width: f32,
    row_top: f32,
    inset: f32,
) -> (f32, f32) {
    let top = row_top + inset;
    if tool == Tool::Attach {
        return (inset, top);
    }
    let mut right = inset;
    for &later in tools.iter().rev() {
        if later == tool {
            break;
        }
        right += TOOL_STEP;
    }
    (width - right - COMPONENT_COMPOSER_BUTTON_SIZE, top)
}

/// The grown bubble holding `tools` in a bar `width` wide.
pub(super) fn bubble_size(tools: &[Tool], width: f32) -> Option<BubbleSize> {
    let first = *tools.first()?;
    let start = bubble_place(first, tools, width).0 - COMPONENT_COMPOSER_BUBBLE_PADDING;
    let end = width - COMPONENT_COMPOSER_BUBBLE_INSET;
    Some(BubbleSize {
        end,
        width: end - start,
        rise: BUBBLE_RISE,
        fillet: COMPONENT_COMPOSER_BUBBLE_FILLET,
        top_radius: f32::midpoint(BUBBLE_RISE, COMPONENT_COMPOSER_BUBBLE_OVERLAP),
        start_share: COMPONENT_COMPOSER_BUBBLE_START_SHARE,
    })
}

/// The outline of a bar `width` × `height` with corners of `radius`, and the bubble when there is
/// one, added to `builder` (a fill or a stroke) at `origin`, token lengths times `scale`.
pub(super) fn outline(
    mut builder: PathBuilder,
    origin: Point<Pixels>,
    scale: f32,
    size: (f32, f32),
    radius: f32,
    bubble: Option<BubbleShape>,
) -> PathBuilder {
    let (width, height) = size;
    let r = radius.min(height / 2.0).min(width / 2.0).max(0.0);
    let at = |x: f32, y: f32| origin + point(px(x * scale), px(y * scale));
    let radii = |radius: f32| point(px(radius * scale), px(radius * scale));
    builder.move_to(at(r, 0.0));
    if let Some(bubble) = bubble {
        let (f, t) = (bubble.fillet, bubble.top_radius);
        builder.line_to(at(bubble.start - f, 0.0));
        builder.arc_to(radii(f), px(0.0), false, false, at(bubble.start, -f));
        builder.line_to(at(bubble.start, -bubble.rise + t));
        builder.arc_to(
            radii(t),
            px(0.0),
            false,
            true,
            at(bubble.start + t, -bubble.rise),
        );
        builder.line_to(at(bubble.end - t, -bubble.rise));
        builder.arc_to(
            radii(t),
            px(0.0),
            false,
            true,
            at(bubble.end, -bubble.rise + t),
        );
        builder.line_to(at(bubble.end, -f));
        builder.arc_to(radii(f), px(0.0), false, false, at(bubble.end + f, 0.0));
    }
    builder.line_to(at(width - r, 0.0));
    builder.arc_to(radii(r), px(0.0), false, true, at(width, r));
    builder.line_to(at(width, height - r));
    builder.arc_to(radii(r), px(0.0), false, true, at(width - r, height));
    builder.line_to(at(r, height));
    builder.arc_to(radii(r), px(0.0), false, true, at(0.0, height - r));
    builder.line_to(at(0.0, r));
    builder.arc_to(radii(r), px(0.0), false, true, at(r, 0.0));
    builder.close();
    builder
}

/// The outline grown `distance` outward, for the focus ring and its halo: drawn as fills rather
/// than strokes, whose inner edge folds over itself where a shoulder is tighter than the stroke
/// is wide. Corners grow by `distance`, the hollow shoulders shrink by it down to a sharp corner,
/// and the result is in a box whose origin is `distance` up and left of the bar's.
pub(super) fn outset(
    size: (f32, f32),
    radius: f32,
    bubble: Option<BubbleShape>,
    distance: f32,
) -> ((f32, f32), f32, Option<BubbleShape>) {
    let grown = (size.0 + 2.0 * distance, size.1 + 2.0 * distance);
    let bubble = bubble.map(|bubble| BubbleShape {
        start: bubble.start,
        end: bubble.end + 2.0 * distance,
        rise: bubble.rise,
        fillet: (bubble.fillet - distance).max(0.0),
        top_radius: bubble.top_radius + distance,
    });
    (grown, radius + distance, bubble)
}

/// Whether one line of `text_width` fits a field whose text box is `single_line_width` wide.
pub(super) fn fits_on_one_line(text: &str, text_width: f32, single_line_width: f32) -> bool {
    !text.contains('\n') && text_width <= single_line_width
}

// Where each pose falls in a hop, as a share of its duration (the owner's mockup).
const SQUASH_AT: f32 = 0.12;
const ARC_TOP_AT: f32 = 0.55;
const LANDING_AT: f32 = 0.82;
const SETTLE_AT: f32 = 0.92;
/// At the arc's top, this share of the way is still ahead, before the lift.
const ARC_TOP_SHARE_AHEAD: f32 = 0.45;
/// The disc fades out (or in) between these shares of the hop, mid-flight.
const DISC_FADE_FROM: f32 = 0.3;
const DISC_FADE_TO: f32 = 0.7;

/// A button in flight: its top-left corner unscaled, and its scale about its centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct HopPose {
    pub x: f32,
    pub y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
}

/// The pose at `progress` (eased) of a hop from `from` to `to`, arcing `lift` above the way.
pub(super) fn hop_pose(from: (f32, f32), to: (f32, f32), lift: f32, progress: f32) -> HopPose {
    let (dx, dy) = (from.0 - to.0, from.1 - to.1);
    // FLIP keyframes: the offset from the landing place, then the scale.
    let keyframes = [
        (0.0, dx, dy, 1.0, 1.0),
        (
            SQUASH_AT,
            dx,
            dy,
            COMPONENT_COMPOSER_HOP_SQUASH_X,
            COMPONENT_COMPOSER_HOP_SQUASH_Y,
        ),
        (
            ARC_TOP_AT,
            dx * ARC_TOP_SHARE_AHEAD,
            dy * ARC_TOP_SHARE_AHEAD - lift,
            COMPONENT_COMPOSER_HOP_STRETCH_X,
            COMPONENT_COMPOSER_HOP_STRETCH_Y,
        ),
        (
            LANDING_AT,
            0.0,
            0.0,
            COMPONENT_COMPOSER_HOP_LAND_X,
            COMPONENT_COMPOSER_HOP_LAND_Y,
        ),
        (
            SETTLE_AT,
            0.0,
            0.0,
            COMPONENT_COMPOSER_HOP_SETTLE_X,
            COMPONENT_COMPOSER_HOP_SETTLE_Y,
        ),
        (1.0, 0.0, 0.0, 1.0, 1.0),
    ];
    let progress = progress.clamp(0.0, 1.0);
    let mut pose = (0.0, 0.0, 1.0, 1.0);
    for pair in keyframes.windows(2) {
        let (from_key, to_key) = (pair[0], pair[1]);
        if progress <= to_key.0 {
            let share = (progress - from_key.0) / (to_key.0 - from_key.0);
            let lerp = |a: f32, b: f32| a + (b - a) * share;
            pose = (
                lerp(from_key.1, to_key.1),
                lerp(from_key.2, to_key.2),
                lerp(from_key.3, to_key.3),
                lerp(from_key.4, to_key.4),
            );
            break;
        }
    }
    HopPose {
        x: to.0 + pose.0,
        y: to.1 + pose.1,
        scale_x: pose.2,
        scale_y: pose.3,
    }
}

/// The arc's lift: higher up to the bubble than home.
pub(super) fn hop_lift(is_going_up: bool) -> f32 {
    if is_going_up {
        COMPONENT_COMPOSER_HOP_LIFT_UP
    } else {
        COMPONENT_COMPOSER_HOP_LIFT_DOWN
    }
}

/// The hop's easing over its whole length, as the web's animation easing.
pub(super) fn hop_easing() -> Easing {
    let [x1, y1, x2, y2] = COMPONENT_COMPOSER_HOP_EASING;
    // The token is a valid curve; a broken one only loses the easing.
    Easing::cubic_bezier(x1, y1, x2, y2).unwrap_or(Easing::Linear)
}

/// When the hop of the button `order`-th to leave starts, in milliseconds after the switch: up
/// to the bubble the one nearest its end goes first, home the first one does.
pub(super) fn hop_start_milliseconds(order: usize) -> f32 {
    let mut start = millis(COMPONENT_COMPOSER_HOP_DELAY.0);
    for _ in 0..order {
        start += millis(COMPONENT_COMPOSER_HOP_STAGGER.0);
    }
    start
}

pub(super) fn hop_duration_milliseconds() -> f32 {
    millis(COMPONENT_COMPOSER_HOP_DURATION.0)
}

pub(super) fn reduced_hop_milliseconds() -> f32 {
    millis(COMPONENT_COMPOSER_HOP_REDUCED_DURATION.0)
}

/// How long the whole switch of `count` buttons lasts, in milliseconds.
pub(super) fn switch_milliseconds(count: usize, is_reduced_motion: bool) -> f32 {
    if is_reduced_motion {
        reduced_hop_milliseconds()
    } else {
        hop_start_milliseconds(count.saturating_sub(1)) + hop_duration_milliseconds()
    }
}

/// How much of the disc shows at `progress` (raw) of a hop: it fades while the button flies.
pub(super) fn disc_share(progress: f32, is_going_up: bool) -> f32 {
    let faded = ((progress - DISC_FADE_FROM) / (DISC_FADE_TO - DISC_FADE_FROM)).clamp(0.0, 1.0);
    if is_going_up { 1.0 - faded } else { faded }
}

/// Token durations are a few hundred milliseconds: exact in `f32`.
fn millis(milliseconds: u64) -> f32 {
    f32::from(u16::try_from(milliseconds).unwrap_or(u16::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Tool; 4] = [Tool::Attach, Tool::Gif, Tool::Emoji, Tool::Send];

    #[test]
    fn the_toolbar_ends_its_inset_and_padding_from_the_bar_s_end() {
        assert_eq!(
            bubble_place(Tool::Send, &ALL, 600.0),
            (600.0 - 42.0 - 40.0, TOOLBAR_TOP)
        );
        assert_eq!(
            bubble_place(Tool::Emoji, &ALL, 600.0).0,
            600.0 - 42.0 - 44.0 - 40.0
        );
        // The rule's room sits between the attach button and the GIF one.
        assert_eq!(
            bubble_place(Tool::Attach, &ALL, 600.0).0,
            600.0 - 42.0 - 3.0 * 44.0 - RULE_ROOM - 40.0
        );
    }

    #[test]
    fn the_bubble_wraps_its_buttons_with_its_padding() {
        let size = bubble_size(&ALL, 600.0).unwrap_or_else(|| unreachable!());
        assert_eq!(size.end, 600.0 - COMPONENT_COMPOSER_BUBBLE_INSET);
        let start = bubble_place(Tool::Attach, &ALL, 600.0).0 - COMPONENT_COMPOSER_BUBBLE_PADDING;
        assert!((size.end - size.width - start).abs() < 1e-3);
        // Its top is the buttons' top less its padding; its bottom runs into the bar.
        assert_eq!(-size.rise, TOOLBAR_TOP - COMPONENT_COMPOSER_BUBBLE_PADDING);
        assert!(bubble_size(&[], 600.0).is_none());
    }

    #[test]
    fn the_right_shoulder_clears_the_bar_s_corner() {
        let size = bubble_size(&ALL, 600.0).unwrap_or_else(|| unreachable!());
        let shape = bubble_at_progress(size, 1.0).unwrap_or_else(|| unreachable!());
        assert!(shape.end + shape.fillet <= 600.0 - COMPONENT_COMPOSER_RADIUS_MULTILINE);
    }

    #[test]
    fn the_bubble_grows_from_nothing_and_bounces_past_its_rise() {
        let size = bubble_size(&ALL, 600.0).unwrap_or_else(|| unreachable!());
        assert!(bubble_at_progress(size, 0.0).is_none());
        let small = bubble_at_progress(size, 0.1).unwrap_or_else(|| unreachable!());
        assert!(small.fillet <= small.rise / 2.0);
        assert!(small.end - small.start < size.width);
        let bounced = bubble_at_progress(size, 1.15).unwrap_or_else(|| unreachable!());
        assert!(bounced.rise > size.rise);
        assert!((bounced.end - bounced.start - size.width).abs() < 1e-3);
    }

    #[test]
    fn the_bar_s_corners_calm_down_as_the_bubble_grows() {
        assert_eq!(bar_radius_at_progress(0.0), COMPONENT_COMPOSER_RADIUS);
        assert_eq!(
            bar_radius_at_progress(1.3),
            COMPONENT_COMPOSER_RADIUS_MULTILINE
        );
    }

    #[test]
    fn row_places_put_attach_first_and_the_others_at_the_end() {
        assert_eq!(row_place(Tool::Attach, &ALL, 600.0, 36.0, 6.0), (6.0, 42.0));
        assert_eq!(
            row_place(Tool::Send, &ALL, 600.0, 36.0, 6.0),
            (600.0 - 6.0 - 40.0, 42.0)
        );
        assert_eq!(
            row_place(Tool::Gif, &ALL, 600.0, 36.0, 6.0).0,
            600.0 - 6.0 - 88.0 - 40.0
        );
    }

    #[test]
    fn a_hop_squashes_arcs_up_lands_and_settles() {
        let (from, to) = ((10.0, 50.0), (500.0, -38.0));
        let start = hop_pose(from, to, 16.0, 0.0);
        assert_eq!((start.x, start.y, start.scale_x), (10.0, 50.0, 1.0));
        let squash = hop_pose(from, to, 16.0, SQUASH_AT);
        assert!(squash.scale_x > 1.0 && squash.scale_y < 1.0);
        let top = hop_pose(from, to, 16.0, ARC_TOP_AT);
        assert!(top.scale_y > 1.0 && top.y < to.1 + (from.1 - to.1) * ARC_TOP_SHARE_AHEAD);
        let landing = hop_pose(from, to, 16.0, LANDING_AT);
        assert_eq!((landing.x, landing.y), to);
        assert!(landing.scale_x > 1.0 && landing.scale_y < 1.0);
        assert_eq!(
            hop_pose(from, to, 16.0, 1.0),
            HopPose {
                x: 500.0,
                y: -38.0,
                scale_x: 1.0,
                scale_y: 1.0
            }
        );
    }

    #[test]
    fn the_disc_fades_mid_flight() {
        assert_eq!(disc_share(0.0, true), 1.0);
        assert_eq!(disc_share(1.0, true), 0.0);
        assert_eq!(disc_share(0.0, false), 0.0);
        assert_eq!(disc_share(1.0, false), 1.0);
    }

    #[test]
    fn buttons_leave_one_after_the_other() {
        assert_eq!(hop_start_milliseconds(0), 60.0);
        assert_eq!(hop_start_milliseconds(3), 180.0);
        assert_eq!(switch_milliseconds(4, false), 440.0);
        assert_eq!(switch_milliseconds(4, true), 150.0);
    }

    #[test]
    fn the_ring_s_outline_grows_around_the_bubble_and_tightens_its_shoulders() {
        let bubble = BubbleShape {
            start: 300.0,
            end: 500.0,
            rise: 44.0,
            fillet: 14.0,
            top_radius: 28.0,
        };
        let (size, radius, grown) = outset((600.0, 56.0), 22.0, Some(bubble), 2.0);
        assert_eq!((size, radius), ((604.0, 60.0), 24.0));
        // In the grown box, 2 px up and left: the sides move out by 2 px each.
        let grown = grown.unwrap_or_else(|| unreachable!());
        assert_eq!((grown.start - 2.0, grown.end - 2.0), (298.0, 502.0));
        assert_eq!(-grown.rise - 2.0, -bubble.rise - 2.0);
        assert_eq!((grown.fillet, grown.top_radius), (12.0, 30.0));
        // A shoulder tighter than the halo becomes a sharp corner, never a fold.
        let (_, _, wide) = outset((600.0, 56.0), 22.0, Some(bubble), 20.0);
        assert_eq!(wide.map(|shape| shape.fillet), Some(0.0));
    }

    #[test]
    fn one_line_fits_until_its_text_is_wider_or_breaks() {
        assert!(fits_on_one_line("hello", 40.0, 300.0));
        assert!(!fits_on_one_line("hello", 301.0, 300.0));
        assert!(!fits_on_one_line("a\nb", 10.0, 300.0));
    }
}
