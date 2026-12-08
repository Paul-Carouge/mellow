//! `ProfileCard.svelte` (DESIGN.md §5.7, the owner's validated mockup of 2026-12-07): one outline
//! for the card and a bump rising under the avatar, the banner in a rounded frame (or a veil of
//! the avatar's tint), the name with the presence as a pill, a dotted rule, then the caller's
//! content above a soft wave with two stars. The profile window, the hover card and the settings
//! preview draw it. The bump's geometry is `profile-card-shape.ts`'s.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Bounds, Hsla, IntoElement, ParentElement as _, PathBuilder, Pixels, Point,
    Styled as _, canvas, div, fill, linear_color_stop, linear_gradient, point, px, size,
};

use super::{ShownStatus, StatusIndicator, icon, shadow, with_type};
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_PROFILE_CARD_AVATAR_RING_WIDTH, COMPONENT_PROFILE_CARD_AVATAR_SIZE,
    COMPONENT_PROFILE_CARD_BULLET_SIZE, COMPONENT_PROFILE_CARD_BUMP_FILLET_RADIUS,
    COMPONENT_PROFILE_CARD_BUMP_INSET, COMPONENT_PROFILE_CARD_BUMP_RADIUS,
    COMPONENT_PROFILE_CARD_BUMP_RISE, COMPONENT_PROFILE_CARD_CONTENT_GAP,
    COMPONENT_PROFILE_CARD_DOTS_END_SIZE, COMPONENT_PROFILE_CARD_DOTS_SIZE,
    COMPONENT_PROFILE_CARD_DOTS_SPACING, COMPONENT_PROFILE_CARD_FOOT_GAP,
    COMPONENT_PROFILE_CARD_FRAME_INSET, COMPONENT_PROFILE_CARD_FRAME_RADIUS,
    COMPONENT_PROFILE_CARD_NAME_GAP, COMPONENT_PROFILE_CARD_PADDING, COMPONENT_PROFILE_CARD_RADIUS,
    COMPONENT_PROFILE_CARD_STAR_BOTTOM_LARGE, COMPONENT_PROFILE_CARD_STAR_BOTTOM_SMALL,
    COMPONENT_PROFILE_CARD_STAR_INSET_LARGE, COMPONENT_PROFILE_CARD_STAR_INSET_SMALL,
    COMPONENT_PROFILE_CARD_STAR_SIZE, COMPONENT_PROFILE_CARD_STAR_SMALL_SIZE,
    COMPONENT_PROFILE_CARD_STATUS_HEIGHT, COMPONENT_PROFILE_CARD_TILE_PADDING_BLOCK,
    COMPONENT_PROFILE_CARD_TILE_PADDING_INLINE, COMPONENT_PROFILE_CARD_TILE_RADIUS,
    COMPONENT_PROFILE_CARD_WAVE_HEIGHT, COMPONENT_STATUS_SIZE_SMALL, SPACE_2XS, SPACE_SM, SPACE_XS,
    TYPE_BODY, TYPE_BODY_SM, TYPE_CATEGORY,
};
use crate::theme::{color, length, theme, token_pixel_scale};

/// The banner's framing, as the crop dialog's (5:2).
const BANNER_WIDTH_PER_HEIGHT: f32 = 5.0 / 2.0;
/// How far the bump's outline runs into the card, as a share of its rise, so the fills overlap.
const OVERLAP_SHARE_OF_RISE: f32 = 0.05;
/// The wave's crests, in a 300 × 56 box stretched to the card (`PROFILE_WAVE_PATH` on the web).
const WAVE_BOX: (f32, f32) = (300.0, 56.0);
const WAVE_START_Y: f32 = 20.0;
/// Each crest as two control points and an end, in the wave box (the web's `S` reflections spelled out).
const WAVE_CURVES: [[(f32, f32); 3]; 3] = [
    [(40.0, 8.0), (80.0, 8.0), (120.0, 17.0)],
    [(160.0, 26.0), (200.0, 28.0), (240.0, 17.0)],
    [(280.0, 6.0), (290.0, 8.0), (300.0, 12.0)],
];

/// The bump's outline in a box whose top is the bump's top: where its points fall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileBump {
    pub width: f32,
    pub height: f32,
    /// From the box's start to the disc's centre.
    pub centre_x: f32,
    tangent: (f32, f32),
    is_large_arc: bool,
}

/// The bump of a disc of `radius` rising `rise` above the card edge, with fillets of
/// `fillet_radius` tangent to both; `None` for a bump that cannot be drawn.
#[must_use]
pub fn profile_bump(radius: f32, rise: f32, fillet_radius: f32) -> Option<ProfileBump> {
    if !(radius > 0.0 && fillet_radius > 0.0 && rise > 0.0 && rise < 2.0 * radius) {
        return None;
    }
    let centre_to_fillet_y = radius - (rise - fillet_radius);
    let centre_distance = radius + fillet_radius;
    let centre_to_fillet_x = (centre_distance.powi(2) - centre_to_fillet_y.powi(2)).sqrt();
    Some(ProfileBump {
        width: 2.0 * centre_to_fillet_x,
        height: rise * (1.0 + OVERLAP_SHARE_OF_RISE),
        centre_x: centre_to_fillet_x,
        tangent: (
            centre_to_fillet_x - radius * centre_to_fillet_x / centre_distance,
            radius - radius * centre_to_fillet_y / centre_distance,
        ),
        is_large_arc: centre_to_fillet_y < 0.0,
    })
}

/// The bump drawn by the tokens.
fn token_bump() -> ProfileBump {
    // The tokens draw a bump: a rise under the disc's diameter (a test holds it).
    profile_bump(
        COMPONENT_PROFILE_CARD_BUMP_RADIUS,
        COMPONENT_PROFILE_CARD_BUMP_RISE,
        COMPONENT_PROFILE_CARD_BUMP_FILLET_RADIUS,
    )
    .unwrap_or(ProfileBump {
        width: 0.0,
        height: 0.0,
        centre_x: 0.0,
        tangent: (0.0, 0.0),
        is_large_arc: false,
    })
}

/// The bump's outline, its token lengths multiplied by `scale` (`token_pixel_scale`).
fn bump_path(bump: ProfileBump, origin: Point<Pixels>, scale: f32) -> PathBuilder {
    let rise = COMPONENT_PROFILE_CARD_BUMP_RISE;
    let fillet = px(COMPONENT_PROFILE_CARD_BUMP_FILLET_RADIUS * scale);
    let radius = px(COMPONENT_PROFILE_CARD_BUMP_RADIUS * scale);
    let at = |x: f32, y: f32| origin + point(px(x * scale), px(y * scale));
    let mut builder = PathBuilder::fill();
    builder.move_to(at(0.0, bump.height));
    builder.line_to(at(0.0, rise));
    builder.arc_to(
        point(fillet, fillet),
        px(0.0),
        false,
        false,
        at(bump.tangent.0, bump.tangent.1),
    );
    builder.arc_to(
        point(radius, radius),
        px(0.0),
        bump.is_large_arc,
        true,
        at(bump.width - bump.tangent.0, bump.tangent.1),
    );
    builder.arc_to(
        point(fillet, fillet),
        px(0.0),
        false,
        false,
        at(bump.width, rise),
    );
    builder.line_to(at(bump.width, bump.height));
    builder.close();
    builder
}

/// The wave at the card's foot, its bottom corners rounded with the card's (`scale` as the bump's).
fn wave_path(bounds: Bounds<Pixels>, scale: f32) -> PathBuilder {
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    let (box_width, box_height) = WAVE_BOX;
    let at = |x: f32, y: f32| {
        bounds.origin + point(px(x * width / box_width), px(y * height / box_height))
    };
    let corner = (COMPONENT_PROFILE_CARD_RADIUS * scale).min(height);
    let mut builder = PathBuilder::fill();
    builder.move_to(at(0.0, WAVE_START_Y));
    for [first, second, end] in WAVE_CURVES {
        builder.cubic_bezier_to(
            at(end.0, end.1),
            at(first.0, first.1),
            at(second.0, second.1),
        );
    }
    let bottom_right = bounds.origin + point(px(width), px(height));
    let bottom_left = bounds.origin + point(px(0.0), px(height));
    let round = point(px(corner), px(corner));
    builder.line_to(bottom_right - point(px(0.0), px(corner)));
    builder.arc_to(
        round,
        px(0.0),
        false,
        true,
        bottom_right - point(px(corner), px(0.0)),
    );
    builder.line_to(bottom_left + point(px(corner), px(0.0)));
    builder.arc_to(
        round,
        px(0.0),
        false,
        true,
        bottom_left - point(px(0.0), px(corner)),
    );
    builder.close();
    builder
}

/// The frame's height in a card `card_width` wide: the banner keeps its 5:2 framing.
#[must_use]
pub fn profile_frame_height(card_width: f32) -> f32 {
    (card_width - 2.0 * COMPONENT_PROFILE_CARD_FRAME_INSET) / BANNER_WIDTH_PER_HEIGHT
}

/// No banner picture: a veil of the person's avatar tint.
#[must_use]
pub fn profile_banner_veil(tint: Hsla) -> AnyElement {
    div()
        .size_full()
        .rounded(length(COMPONENT_PROFILE_CARD_FRAME_RADIUS))
        .bg(linear_gradient(
            160.0,
            linear_color_stop(tint.opacity(0.6), 0.0),
            linear_color_stop(tint.opacity(0.2), 1.0),
        ))
        .into_any_element()
}

/// The presence as a pill beside the name.
#[must_use]
pub fn presence_pill(
    status: ShownStatus,
    label: impl Into<gpui::SharedString>,
    cx: &App,
) -> AnyElement {
    let tokens = theme(cx);
    with_type(div(), TYPE_BODY_SM)
        .flex()
        .flex_none()
        .items_center()
        .gap(length(SPACE_2XS))
        .h(length(COMPONENT_PROFILE_CARD_STATUS_HEIGHT))
        .pl(length(SPACE_XS))
        .pr(length(SPACE_SM))
        .rounded_full()
        .bg(color(tokens.component_profile_card_status_background))
        .text_color(color(tokens.component_profile_card_status_text))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(StatusIndicator::new(status, COMPONENT_STATUS_SIZE_SMALL))
        .child(label.into())
        .into_any_element()
}

/// A section's heading with its accent bullet.
#[must_use]
pub fn bullet_heading(text: impl Into<gpui::SharedString>, cx: &App) -> gpui::Div {
    let tokens = theme(cx);
    with_type(div(), TYPE_CATEGORY)
        .flex()
        .items_center()
        .gap(length(SPACE_XS))
        .text_color(color(tokens.component_profile_popover_section_label_text))
        .child(
            div()
                .flex_none()
                .size(length(COMPONENT_PROFILE_CARD_BULLET_SIZE))
                .rounded_full()
                .bg(color(tokens.component_profile_card_bullet_color)),
        )
        .child(text.into())
}

/// A date (or any fact) as a tile: its label above its value, both whole.
#[must_use]
pub fn profile_tile(
    label: impl Into<gpui::SharedString>,
    value: impl Into<gpui::SharedString>,
    cx: &App,
) -> gpui::Div {
    let tokens = theme(cx);
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .px(length(COMPONENT_PROFILE_CARD_TILE_PADDING_INLINE))
        .py(length(COMPONENT_PROFILE_CARD_TILE_PADDING_BLOCK))
        .rounded(length(COMPONENT_PROFILE_CARD_TILE_RADIUS))
        .bg(color(tokens.component_profile_card_tile_background))
        .child(
            with_type(div(), TYPE_BODY_SM)
                .text_color(color(tokens.component_profile_card_tile_label_text))
                .child(label.into()),
        )
        .child(
            with_type(div(), TYPE_BODY)
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(color(tokens.component_profile_card_tile_value_text))
                .child(value.into()),
        )
}

/// The hover card's shadow, its own layer under the bump: on the card itself it would darken the
/// bump's foot, which is painted before the card.
fn raised_card_shadow(cx: &App) -> impl IntoElement {
    div()
        .absolute()
        .top(length(COMPONENT_PROFILE_CARD_BUMP_RISE))
        .bottom_0()
        .left_0()
        .right_0()
        .rounded(length(COMPONENT_PROFILE_CARD_RADIUS))
        .shadow(shadow(theme(cx).component_profile_hover_card_shadow))
}

/// The dotted rule under the name: small dots, a larger one at each end. The voice panel draws
/// the same one under its head.
pub fn dotted_rule(cx: &App) -> impl IntoElement {
    let tokens = theme(cx);
    let dot = color(tokens.component_profile_card_dots_color);
    let end = color(tokens.component_profile_card_dots_end_color);
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let middle = bounds.origin.y + bounds.size.height / 2.0;
            // In token pixels, scaled to the window's text size where painted.
            let scale = token_pixel_scale(window);
            let width = f32::from(bounds.size.width) / scale;
            let paint_dot = |window: &mut gpui::Window, x: f32, diameter: f32, colour: Hsla| {
                let (x, diameter) = (x * scale, diameter * scale);
                let origin = point(
                    bounds.origin.x + px(x - diameter / 2.0),
                    middle - px(diameter / 2.0),
                );
                window.paint_quad(
                    fill(
                        Bounds::new(origin, size(px(diameter), px(diameter))),
                        colour,
                    )
                    .corner_radii(px(diameter / 2.0)),
                );
            };
            let end_size = COMPONENT_PROFILE_CARD_DOTS_END_SIZE;
            paint_dot(window, end_size / 2.0, end_size, end);
            paint_dot(window, width - end_size / 2.0, end_size, end);
            let mut x = end_size + COMPONENT_PROFILE_CARD_DOTS_SPACING;
            while x < width - end_size - COMPONENT_PROFILE_CARD_DOTS_SPACING / 2.0 {
                paint_dot(window, x, COMPONENT_PROFILE_CARD_DOTS_SIZE, dot);
                x += COMPONENT_PROFILE_CARD_DOTS_SPACING;
            }
        },
    )
    .w_full()
    .h(length(COMPONENT_PROFILE_CARD_DOTS_END_SIZE))
}

/// What a profile card shows; the caller builds each part.
pub struct ProfileCardParts {
    /// The card's own colour: the bump and the avatar's ring are cut from it.
    pub surface: Hsla,
    /// The card's width, for the banner's 5:2 frame.
    pub width: f32,
    /// Fills the frame: the banner picture, or `profile_banner_veil`.
    pub banner: AnyElement,
    /// The avatar at `component.profile-card.avatar-size`, its presence already on it.
    pub avatar: AnyElement,
    /// The name (and its role icon), as a heading.
    pub name: AnyElement,
    pub presence_pill: Option<AnyElement>,
    /// Under the dotted rule: actions, sections.
    pub body: Vec<AnyElement>,
    /// Floats over the page (the hover card): the card casts the hover card's shadow.
    pub is_raised: bool,
}

impl std::fmt::Debug for ProfileCardParts {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProfileCardParts")
            .field("width", &self.width)
            .finish_non_exhaustive()
    }
}

/// The two stars on the wave, painted under the content.
fn foot_stars(star: Hsla) -> [AnyElement; 2] {
    [
        (
            COMPONENT_PROFILE_CARD_STAR_INSET_LARGE,
            COMPONENT_PROFILE_CARD_STAR_BOTTOM_LARGE,
            COMPONENT_PROFILE_CARD_STAR_SIZE,
        ),
        (
            COMPONENT_PROFILE_CARD_STAR_INSET_SMALL,
            COMPONENT_PROFILE_CARD_STAR_BOTTOM_SMALL,
            COMPONENT_PROFILE_CARD_STAR_SMALL_SIZE,
        ),
    ]
    .map(|(inset, bottom, star_size)| {
        div()
            .absolute()
            .right(length(inset))
            .bottom(length(bottom))
            .child(icon(IconName::Star, star_size, star))
            .into_any_element()
    })
}

/// The card, with its bump rising above its box's top by `component.profile-card.bump-rise`.
#[must_use]
pub fn profile_card(parts: ProfileCardParts, cx: &App) -> AnyElement {
    let tokens = theme(cx);
    let surface = parts.surface;
    let bump = token_bump();
    let ring = COMPONENT_PROFILE_CARD_AVATAR_RING_WIDTH;
    let avatar_size = COMPONENT_PROFILE_CARD_AVATAR_SIZE;
    // The avatar sits on the bump's disc, its centre where the disc's is.
    let avatar_left = COMPONENT_PROFILE_CARD_BUMP_INSET + bump.centre_x - avatar_size / 2.0 - ring;
    let avatar_top = COMPONENT_PROFILE_CARD_BUMP_RADIUS
        - COMPONENT_PROFILE_CARD_BUMP_RISE
        - avatar_size / 2.0
        - ring;
    let wave = color(tokens.component_profile_card_wave_color);
    let star = color(tokens.component_profile_card_star_color);

    let bump_outline = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            // A malformed path cannot come from the tokens; drawing nothing is harmless.
            if let Ok(path) = bump_path(bump, bounds.origin, token_pixel_scale(window)).build() {
                window.paint_path(path, surface);
            }
        },
    )
    .absolute()
    .top_0()
    .left(length(COMPONENT_PROFILE_CARD_BUMP_INSET))
    .w(length(bump.width))
    .h(length(bump.height));

    let foot = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            if let Ok(path) = wave_path(bounds, token_pixel_scale(window)).build() {
                window.paint_path(path, wave);
            }
        },
    )
    .absolute()
    .bottom_0()
    .left_0()
    .w_full()
    .h(length(COMPONENT_PROFILE_CARD_WAVE_HEIGHT));

    let name_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(length(SPACE_XS))
        .child(div().min_w_0().child(parts.name))
        .children(parts.presence_pill);

    div()
        .relative()
        .flex_none()
        .w(length(parts.width))
        .pt(length(COMPONENT_PROFILE_CARD_BUMP_RISE))
        .when(parts.is_raised, |card| card.child(raised_card_shadow(cx)))
        .child(bump_outline)
        .child(
            div()
                .relative()
                .flex()
                .flex_col()
                .rounded(length(COMPONENT_PROFILE_CARD_RADIUS))
                .bg(surface)
                .pb(length(
                    COMPONENT_PROFILE_CARD_WAVE_HEIGHT + COMPONENT_PROFILE_CARD_FOOT_GAP,
                ))
                // Painted first, so the content draws over the wave and the stars.
                .child(foot)
                .children(foot_stars(star))
                .child(
                    div()
                        .mx(length(COMPONENT_PROFILE_CARD_FRAME_INSET))
                        .mt(length(COMPONENT_PROFILE_CARD_FRAME_INSET))
                        .h(length(profile_frame_height(parts.width)))
                        .rounded(length(COMPONENT_PROFILE_CARD_FRAME_RADIUS))
                        .bg(color(tokens.component_profile_popover_banner))
                        .child(parts.banner),
                )
                .child(
                    // The ring is drawn around the avatar, in the card's colour, over the frame.
                    div()
                        .absolute()
                        .left(length(avatar_left))
                        .top(length(avatar_top))
                        .p(length(ring))
                        .rounded_full()
                        .bg(surface)
                        .child(parts.avatar),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(length(COMPONENT_PROFILE_CARD_CONTENT_GAP))
                        .px(length(COMPONENT_PROFILE_CARD_PADDING))
                        .pt(length(COMPONENT_PROFILE_CARD_NAME_GAP))
                        .child(name_row)
                        .child(dotted_rule(cx))
                        .children(parts.body),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fillets_touch_the_disc_and_the_edge() {
        let (radius, rise, fillet) = (62.0_f32, 40.0_f32, 14.0_f32);
        let bump = profile_bump(radius, rise, fillet).expect("a drawable bump");
        let distance = (bump.centre_x.powi(2) + (radius - (rise - fillet)).powi(2)).sqrt();
        assert!((distance - (radius + fillet)).abs() < 1e-3);
        assert!((bump.width - 2.0 * bump.centre_x).abs() < 1e-3);
        assert!(!bump.is_large_arc);
    }

    #[test]
    fn the_tokens_draw_a_bump() {
        assert!(
            profile_bump(
                COMPONENT_PROFILE_CARD_BUMP_RADIUS,
                COMPONENT_PROFILE_CARD_BUMP_RISE,
                COMPONENT_PROFILE_CARD_BUMP_FILLET_RADIUS
            )
            .is_some()
        );
        let origin = point(px(0.0), px(0.0));
        assert!(bump_path(token_bump(), origin, 1.0).build().is_ok());
        let foot = Bounds::new(
            origin,
            size(px(300.0), px(COMPONENT_PROFILE_CARD_WAVE_HEIGHT)),
        );
        assert!(wave_path(foot, 1.0).build().is_ok());
    }

    #[test]
    fn a_bump_that_cannot_be_drawn_is_refused() {
        assert!(profile_bump(10.0, 25.0, 4.0).is_none());
        assert!(profile_bump(10.0, 0.0, 4.0).is_none());
        assert!(profile_bump(20.0, 36.0, 6.0).is_some_and(|bump| bump.is_large_arc));
    }
}
