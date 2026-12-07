//! A person's hover card (`ProfileHoverCard.svelte`, `hover-card-placement.ts`, DESIGN.md §5.7.2):
//! a glance at who this is, after the pointer or keyboard focus rests on their name. It repeats
//! what the trigger's name says and what the modal gives in full, so it takes no focus and has no
//! accessible role; "View profile" is out of the Tab order (Enter on the trigger opens the modal).

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, Bounds, Context, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, Size, StatefulInteractiveElement as _,
    Styled as _, Window, anchored, canvas, deferred, div, point, prelude::FluentBuilder as _, px,
};
use mellow_client_core::shared_logic::format::display_name;
use mellow_client_core::shared_logic::markdown::{BlockNode, InlineNode};
use mellow_client_core::shared_logic::profiles::UserProfileLoad;

use super::ProfileSurfaces;
use super::facts::profile_facts;
use super::modal::card_pictures;
use crate::components::{
    Button, ButtonVariant, ProfileCardParts, bullet_heading, easing, presence_pill, profile_card,
    profile_tile, with_type,
};
use crate::home::{presence_name, shown_presence};
use crate::i18n::strings;
use crate::messages::{MessageBody, MessageMarkdown, day_divider_label, local_day_of};
use crate::theme::tokens::{
    COMPONENT_PROFILE_HOVER_CARD_ENTER_OFFSET, COMPONENT_PROFILE_HOVER_CARD_MARGIN,
    COMPONENT_PROFILE_HOVER_CARD_OFFSET, COMPONENT_PROFILE_HOVER_CARD_ROLE_LIMIT,
    COMPONENT_PROFILE_HOVER_CARD_WIDTH, MOTION_DURATION_FAST, MOTION_EASING_ENTER, SPACE_2XS,
    TYPE_BODY_SM,
};
use crate::theme::{animation_duration, color, length, theme};

/// Where a card goes beside its trigger: by a column, or under a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HoverCardPlacement {
    /// Rows in a column (the member list): on the side of the column with room, top-aligned.
    Beside,
    /// Names in the conversation (authors, mentions): under the name, or above it.
    Below,
}

/// The side of the trigger the card ended on: its entrance slides from there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HoverCardSide {
    Left,
    Right,
    Below,
    Above,
}

/// `hoverCardPosition`: the card's top left corner and side. `column` is the box a "beside" card
/// keeps clear of; without one the trigger itself is. A card that fits on neither side goes under
/// the trigger instead. Always inside `viewport` by `margin`.
#[must_use]
pub(crate) fn hover_card_position(
    placement: HoverCardPlacement,
    trigger: Bounds<Pixels>,
    column: Option<Bounds<Pixels>>,
    card: Size<Pixels>,
    viewport: Size<Pixels>,
    offset: Pixels,
    margin: Pixels,
) -> (Point<Pixels>, HoverCardSide) {
    let clamp = |value: Pixels, least: Pixels, most: Pixels| value.min(most).max(least);
    let below_or_above = || {
        let left = clamp(trigger.left(), margin, viewport.width - margin - card.width);
        let below = trigger.bottom() + offset;
        if below + card.height <= viewport.height - margin {
            return (point(left, below), HoverCardSide::Below);
        }
        let above = trigger.top() - offset - card.height;
        if above >= margin {
            return (point(left, above), HoverCardSide::Above);
        }
        let top = clamp(below, margin, viewport.height - margin - card.height);
        (point(left, top), HoverCardSide::Below)
    };
    if placement == HoverCardPlacement::Below {
        return below_or_above();
    }
    let edges = column.unwrap_or(trigger);
    let room_on_left = edges.left() - offset - margin;
    let room_on_right = viewport.width - edges.right() - offset - margin;
    let top = clamp(
        trigger.top(),
        margin,
        viewport.height - margin - card.height,
    );
    let fits_left = room_on_left >= card.width;
    let fits_right = room_on_right >= card.width;
    if fits_left && (!fits_right || room_on_left >= room_on_right) {
        return (
            point(edges.left() - offset - card.width, top),
            HoverCardSide::Left,
        );
    }
    if fits_right {
        return (point(edges.right() + offset, top), HoverCardSide::Right);
    }
    below_or_above()
}

/// About me in a glance: its links wait in the modal, so they are plain text here.
fn without_links(nodes: &[InlineNode]) -> Vec<InlineNode> {
    nodes
        .iter()
        .flat_map(|node| match node {
            InlineNode::Link { children, .. } => without_links(children),
            InlineNode::Strong(children) => vec![InlineNode::Strong(without_links(children))],
            InlineNode::Emphasis(children) => vec![InlineNode::Emphasis(without_links(children))],
            InlineNode::Underline(children) => vec![InlineNode::Underline(without_links(children))],
            InlineNode::Strikethrough(children) => {
                vec![InlineNode::Strikethrough(without_links(children))]
            }
            other => vec![other.clone()],
        })
        .collect()
}

fn glance_body(body: &MessageBody) -> MessageBody {
    MessageBody {
        blocks: body
            .blocks
            .iter()
            .map(|block| match block {
                BlockNode::Paragraph(children) => BlockNode::Paragraph(without_links(children)),
                other => other.clone(),
            })
            .collect(),
        is_jumbo: false,
        names_reader: false,
    }
}

impl ProfileSurfaces {
    #[allow(clippy::too_many_lines)] // One card, in the order it is drawn.
    pub(super) fn render_hover_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let trigger = self.hover.shown.clone()?;
        // Gone with its row (a member regrouped, a message deleted): the card goes too.
        let Some(anchor) = trigger.anchor.upgrade() else {
            cx.defer_in(window, |surfaces, _, cx| surfaces.close_hover_card(cx));
            return None;
        };
        let viewport = window.viewport_size();
        // Anything moving under it closes it; a resize does.
        match self.hover.window_size {
            Some(size) if size != viewport => {
                cx.defer_in(window, |surfaces, _, cx| surfaces.close_hover_card(cx));
                return None;
            }
            _ => self.hover.window_size = Some(viewport),
        }
        let trigger_bounds = (*anchor.read(cx))?;
        let column = trigger
            .column
            .as_ref()
            .and_then(gpui::WeakEntity::upgrade)
            .and_then(|column| *column.read(cx));
        let rem = window.rem_size();
        let width = length(COMPONENT_PROFILE_HOVER_CARD_WIDTH).to_pixels(rem);
        let measured = self.hover.measured_height.get();
        #[cfg(test)]
        {
            self.hover.is_drawn_measured = measured.is_some();
        }
        let (origin, side) = hover_card_position(
            trigger.placement,
            trigger_bounds,
            column,
            Size {
                width,
                height: measured.unwrap_or(px(0.0)),
            },
            viewport,
            length(COMPONENT_PROFILE_HOVER_CARD_OFFSET).to_pixels(rem),
            length(COMPONENT_PROFILE_HOVER_CARD_MARGIN).to_pixels(rem),
        );

        let tokens = theme(cx);
        let catalogue = strings(cx);
        let state = self.session.read(cx).state();
        let facts = profile_facts(&trigger.user, self.guild_id, state);
        let name = display_name(&facts.user).to_owned();
        let surface = color(tokens.component_profile_hover_card_background);
        let card_width = COMPONENT_PROFILE_HOVER_CARD_WIDTH;
        let (banner, avatar) = card_pictures(
            &facts.user,
            Some(facts.presence),
            surface,
            card_width,
            window,
            cx,
        );
        let since = facts
            .server
            .as_ref()
            .map_or(facts.joined_mellow_at_unix_milliseconds, |server| {
                server.joined_at_unix_milliseconds
            });
        // Where they are a member since: this server when one is open, Mellow otherwise.
        let since_label = catalogue.profile_card().member_since_on(
            facts
                .server
                .as_ref()
                .map_or(catalogue.profile_card().mellow(), |server| {
                    server.name.as_str()
                }),
        );
        let since_date = day_divider_label(local_day_of(since), catalogue);
        let about = match self.hover.details.current().clone() {
            UserProfileLoad::Loaded { user_id, profile } if user_id == facts.user.id => self
                .about_body(&profile.about_me)
                .map(|body| std::rc::Rc::new(glance_body(&body))),
            _ => None,
        };
        let chips = facts.server.as_ref().and_then(|server| {
            server.role_chips(
                &name,
                // A count token: a small whole number.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                Some(COMPONENT_PROFILE_HOVER_CARD_ROLE_LIMIT as usize),
                catalogue,
            )
        });
        let entity = cx.entity();
        let view_entity = entity.clone();
        let user = trigger.user.clone();
        let opener = trigger.opener.clone();
        let measured_height = self.hover.measured_height.clone();

        let mut body: Vec<AnyElement> = Vec::new();
        body.extend(facts.custom_status.clone().map(|status| {
            with_type(div(), TYPE_BODY_SM)
                .text_color(color(tokens.component_profile_hover_card_status_text))
                .child(status)
                .into_any_element()
        }));
        body.extend(about.map(|about| {
            div()
                .flex()
                .flex_col()
                .gap(length(SPACE_2XS))
                .child(bullet_heading(catalogue.profile_details().about_me(), cx))
                .child(
                    with_type(div(), TYPE_BODY_SM)
                        .text_color(color(tokens.component_profile_hover_card_about_text))
                        .child(MessageMarkdown::new(
                            ("profile-hover-card-about", trigger.user.id.raw()),
                            about,
                        )),
                )
                .into_any_element()
        }));
        body.extend(chips.map(|chips| {
            div()
                .flex()
                .flex_col()
                .gap(length(SPACE_2XS))
                .child(bullet_heading(catalogue.profile_card().roles(), cx))
                .child(chips)
                .into_any_element()
        }));
        body.push(profile_tile(since_label, since_date, cx).into_any_element());
        body.push(
            Button::new(
                "profile-hover-card-view",
                catalogue.profile_card().view_profile(),
            )
            .variant(ButtonVariant::Primary)
            .full_width()
            .on_click(move |window, cx| {
                let user = user.clone();
                let opener = opener.clone();
                view_entity.update(cx, |surfaces, cx| {
                    surfaces.open_modal(user, opener, window, cx);
                });
            })
            .into_any_element(),
        );
        let profile = profile_card(
            ProfileCardParts {
                surface,
                width: card_width,
                banner,
                avatar,
                name: Self::card_name_heading(&facts, window, cx),
                presence_pill: Some(presence_pill(
                    shown_presence(facts.presence),
                    presence_name(catalogue, facts.presence),
                    cx,
                )),
                body,
                is_raised: true,
            },
            cx,
        );

        let card = div()
            .id("profile-hover-card")
            .debug_selector(|| "profile-hover-card".to_owned())
            .occlude()
            .relative()
            .w(length(card_width))
            // Not until it is measured: placed above its name, it must not flash below first.
            .when(measured.is_none(), |card| card.opacity(0.0))
            .on_hover(move |is_hovered, _, cx| {
                entity.update(cx, |surfaces, cx| {
                    if *is_hovered {
                        surfaces.enter_card();
                    } else {
                        surfaces.leave_card(cx);
                    }
                });
            })
            .child(
                canvas(
                    move |bounds, window, _| {
                        if measured_height.get() != Some(bounds.size.height) {
                            measured_height.set(Some(bounds.size.height));
                            // Placed again with its height, and About me may have grown it: a
                            // refresh during prepaint is dropped, a next frame is not.
                            window.request_animation_frame();
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .child(profile);

        // Slides from the trigger's side as it fades in; at once under reduced motion.
        let enter_offset = COMPONENT_PROFILE_HOVER_CARD_ENTER_OFFSET;
        let (from_x, from_y) = match side {
            HoverCardSide::Left => (enter_offset, 0.0),
            HoverCardSide::Right => (-enter_offset, 0.0),
            HoverCardSide::Below => (0.0, -enter_offset),
            HoverCardSide::Above => (0.0, enter_offset),
        };
        let duration = animation_duration(MOTION_DURATION_FAST, cx);
        let card = if duration == Duration::ZERO || measured.is_none() {
            card.into_any_element()
        } else {
            card.with_animation(
                ("profile-hover-card-enter", trigger.user.id.raw()),
                Animation::new(duration)
                    .with_easing(|progress| easing(MOTION_EASING_ENTER).sample(progress)),
                move |card, progress| {
                    let rest = 1.0 - progress.min(1.0);
                    card.opacity(progress.min(1.0))
                        .left(length(from_x * rest))
                        .top(length(from_y * rest))
                },
            )
            .into_any_element()
        };
        Some(
            deferred(anchored().position(origin).child(card))
                .with_priority(1)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{px, size};

    use super::*;

    fn bounds(left: f32, top: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(left), px(top)), size(px(width), px(height)))
    }

    const CARD: Size<Pixels> = Size {
        width: px(300.0),
        height: px(200.0),
    };
    const VIEWPORT: Size<Pixels> = Size {
        width: px(1280.0),
        height: px(800.0),
    };

    fn place(
        placement: HoverCardPlacement,
        trigger: Bounds<Pixels>,
        column: Option<Bounds<Pixels>>,
    ) -> (Point<Pixels>, HoverCardSide) {
        hover_card_position(placement, trigger, column, CARD, VIEWPORT, px(8.0), px(8.0))
    }

    #[test]
    fn a_member_row_s_card_sits_beside_the_sheet_on_the_side_with_room() {
        let sheet = bounds(1000.0, 60.0, 260.0, 700.0);
        let row = bounds(1008.0, 120.0, 244.0, 42.0);
        assert_eq!(
            place(HoverCardPlacement::Beside, row, Some(sheet)),
            (point(px(692.0), px(120.0)), HoverCardSide::Left)
        );
        // Near the bottom, it stays inside the window.
        let low_row = bounds(1008.0, 760.0, 244.0, 42.0);
        assert_eq!(
            place(HoverCardPlacement::Beside, low_row, Some(sheet)).0.y,
            px(592.0)
        );
    }

    #[test]
    fn a_name_s_card_goes_below_it_or_above_when_there_is_no_room() {
        let name = bounds(400.0, 100.0, 60.0, 24.0);
        assert_eq!(
            place(HoverCardPlacement::Below, name, None),
            (point(px(400.0), px(132.0)), HoverCardSide::Below)
        );
        let low_name = bounds(1200.0, 700.0, 60.0, 24.0);
        assert_eq!(
            place(HoverCardPlacement::Below, low_name, None),
            (point(px(972.0), px(492.0)), HoverCardSide::Above)
        );
    }

    #[test]
    fn about_me_links_are_plain_text_in_the_glance() {
        let nodes = vec![InlineNode::Strong(vec![InlineNode::Link {
            url: "https://example.com".to_owned(),
            children: vec![InlineNode::Text("site".to_owned())],
            is_masked: true,
        }])];
        assert_eq!(
            without_links(&nodes),
            vec![InlineNode::Strong(vec![InlineNode::Text(
                "site".to_owned()
            )])]
        );
    }
}
