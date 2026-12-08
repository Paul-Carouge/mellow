//! The raised card a message's sound, link, checklist, progress bar and poll stand on (owner's
//! validated Soft Anime mockups 3B, 4B, 5C and 6A, `component.message-card.*`, the web's
//! `message-card.ts`, `MessageCardHeading.svelte` and `embeds/EmbedCard.svelte`): one card on its
//! dark lip, a round for its icon, facts in pills, and, for links, the site's tab joined to the
//! card by a hollowed fillet. The tab never passes the card: it keeps `tab-reserve` free at the
//! card's end and a long name wraps inside it, never cut.

use gpui::{
    AnyElement, App, Div, ElementId, Hsla, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Window, div, img, prelude::FluentBuilder as _, relative, svg,
};
use mellow_client_core::DownloadableFile;
use mellow_client_core::shared_logic::link_previews::{
    SiteSealInk, site_initial_of, site_seal_ink_on,
};

use super::picture_for_box;
use super::rich_text::open_message_link;
use crate::components::{Tooltip, icon, lip_shadow, with_type};
use crate::pictures::Animation as PictureAnimation;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_LINK_PREVIEW_BRAND_MARK_SIZE, COMPONENT_MESSAGE_CARD_ACCENT_CHIP_LIP_HEIGHT,
    COMPONENT_MESSAGE_CARD_CHIP_GAP, COMPONENT_MESSAGE_CARD_CHIP_HEIGHT,
    COMPONENT_MESSAGE_CARD_CHIP_PADDING_INLINE, COMPONENT_MESSAGE_CARD_DISC_ICON_SIZE,
    COMPONENT_MESSAGE_CARD_DISC_SIZE, COMPONENT_MESSAGE_CARD_GAP,
    COMPONENT_MESSAGE_CARD_LIP_HEIGHT, COMPONENT_MESSAGE_CARD_PADDING_BLOCK,
    COMPONENT_MESSAGE_CARD_PADDING_INLINE, COMPONENT_MESSAGE_CARD_RADIUS,
    COMPONENT_MESSAGE_CARD_TAB_DISC_SIZE, COMPONENT_MESSAGE_CARD_TAB_FILLET_SIZE,
    COMPONENT_MESSAGE_CARD_TAB_GAP, COMPONENT_MESSAGE_CARD_TAB_ICON_SIZE,
    COMPONENT_MESSAGE_CARD_TAB_PADDING_BOTTOM, COMPONENT_MESSAGE_CARD_TAB_PADDING_END,
    COMPONENT_MESSAGE_CARD_TAB_PADDING_START, COMPONENT_MESSAGE_CARD_TAB_PADDING_TOP,
    COMPONENT_MESSAGE_CARD_TAB_RADIUS, COMPONENT_MESSAGE_CARD_TAB_RESERVE, FONT_WEIGHT_BOLD,
    SPACE_2XS, TYPE_BADGE, TYPE_BODY, TYPE_BODY_SM, TYPE_HEADING_MD,
};
use crate::theme::{YOUTUBE_MARK_ASPECT_RATIO, YOUTUBE_MARK_PATH, color, length, theme};

/// The card itself: its colour, corners, padding, rows and lip. Leaves room under it for the lip.
pub(super) fn raised_card(
    id: ElementId,
    label: SharedString,
    window: &Window,
    cx: &App,
) -> Stateful<Div> {
    let tokens = theme(cx);
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(label)
        .flex()
        .flex_col()
        .gap(length(COMPONENT_MESSAGE_CARD_GAP))
        .w_full()
        .mb(length(COMPONENT_MESSAGE_CARD_LIP_HEIGHT))
        .px(length(COMPONENT_MESSAGE_CARD_PADDING_INLINE))
        .py(length(COMPONENT_MESSAGE_CARD_PADDING_BLOCK))
        .rounded(length(COMPONENT_MESSAGE_CARD_RADIUS))
        .bg(color(tokens.component_message_card_background))
        .shadow(lip_shadow(
            color(tokens.component_message_card_lip),
            COMPONENT_MESSAGE_CARD_LIP_HEIGHT,
            window.rem_size(),
        ))
}

/// A fact in a pill (a length, a size, a count, a licence): wraps, never cut.
pub(super) fn chip(cx: &App) -> Div {
    let tokens = theme(cx);
    with_type(div(), TYPE_BODY_SM)
        .flex()
        .flex_none()
        .items_center()
        .gap(length(COMPONENT_MESSAGE_CARD_CHIP_GAP))
        .min_h(length(COMPONENT_MESSAGE_CARD_CHIP_HEIGHT))
        .px(length(COMPONENT_MESSAGE_CARD_CHIP_PADDING_INLINE))
        .rounded_full()
        .bg(color(tokens.component_message_card_disc_background))
        .font_weight(gpui::FontWeight(f32::from(FONT_WEIGHT_BOLD)))
        .text_color(color(tokens.component_message_card_chip_text))
}

/// The level of a progress bar in an apricot chip on its lip ("75 %").
pub(super) fn accent_chip(text: String, window: &Window, cx: &App) -> Div {
    let tokens = theme(cx);
    with_type(div(), TYPE_BODY)
        .flex()
        .flex_none()
        .items_center()
        .min_h(length(COMPONENT_MESSAGE_CARD_CHIP_HEIGHT))
        .px(length(COMPONENT_MESSAGE_CARD_CHIP_PADDING_INLINE))
        .rounded_full()
        .bg(color(tokens.component_message_card_accent_chip_background))
        .shadow(lip_shadow(
            color(tokens.component_message_card_accent_chip_lip),
            COMPONENT_MESSAGE_CARD_ACCENT_CHIP_LIP_HEIGHT,
            window.rem_size(),
        ))
        .font_weight(gpui::FontWeight(f32::from(FONT_WEIGHT_BOLD)))
        .text_color(color(tokens.component_message_card_accent_chip_text))
        .child(text)
}

/// A card's heading: its icon in an apricot-inked round, its whole title, and what the card says
/// at its end (75 %, 2/4).
pub(super) fn card_heading(
    glyph: IconName,
    title: SharedString,
    trailing: Option<AnyElement>,
    cx: &App,
) -> Div {
    let tokens = theme(cx);
    let disc = length(COMPONENT_MESSAGE_CARD_DISC_SIZE);
    div()
        .flex()
        .items_start()
        .gap(length(crate::theme::tokens::COMPONENT_CHECKLIST_HEADER_GAP))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(disc)
                .rounded_full()
                .bg(color(tokens.component_message_card_disc_background))
                .child(icon(
                    glyph,
                    COMPONENT_MESSAGE_CARD_DISC_ICON_SIZE,
                    color(tokens.component_message_card_disc_icon),
                )),
        )
        .child(
            with_type(div(), TYPE_HEADING_MD)
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .min_h(disc)
                .text_color(color(tokens.component_message_card_title_text))
                .child(div().min_w_0().child(title)),
        )
        .children(trailing.map(|trailing| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .min_h(disc)
                .child(trailing)
        }))
}

/// What the tab's round holds: the site's icon the instance fetched on the light plate, else its
/// seal (its initial on the page's colour), a glyph on the light plate (GitHub's fork,
/// Wikipedia's book), or YouTube's own icon in its colours.
pub(super) enum SiteMark {
    Seal {
        page_colour: Option<u32>,
        site: String,
        /// The link preview's site icon (`LinkPreview::has_icon`).
        icon: Option<DownloadableFile>,
    },
    Glyph(IconName),
    YouTube,
}

/// YouTube's red: its full-colour icon, unaltered, the triangle showing the white plate.
fn site_mark(mark: SiteMark, window: &Window, cx: &App) -> AnyElement {
    let tokens = theme(cx);
    let round = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(length(COMPONENT_MESSAGE_CARD_TAB_DISC_SIZE))
        .rounded_full();
    let plate = color(tokens.component_message_card_site_plate);
    match mark {
        SiteMark::Glyph(glyph) => round
            .bg(plate)
            .child(icon(
                glyph,
                COMPONENT_MESSAGE_CARD_TAB_ICON_SIZE,
                color(tokens.component_message_card_site_plate_ink),
            ))
            .into_any_element(),
        SiteMark::YouTube => round
            .bg(plate)
            .child(
                svg()
                    .path(YOUTUBE_MARK_PATH)
                    .w(length(COMPONENT_LINK_PREVIEW_BRAND_MARK_SIZE))
                    .h(length(
                        COMPONENT_LINK_PREVIEW_BRAND_MARK_SIZE / YOUTUBE_MARK_ASPECT_RATIO,
                    ))
                    .text_color(color(tokens.component_link_preview_brand_mark_red)),
            )
            .into_any_element(),
        SiteMark::Seal {
            site,
            icon: Some(file),
            ..
        } => {
            let initial = site_initial_of(&site);
            let ink = color(tokens.component_message_card_site_plate_ink);
            // On the light plate, as on the web: many sites draw dark marks on transparency. An
            // icon that cannot be loaded leaves the site's initial on the plate.
            round
                .bg(plate)
                .child(
                    img(picture_for_box(
                        file,
                        COMPONENT_LINK_PREVIEW_BRAND_MARK_SIZE,
                        COMPONENT_LINK_PREVIEW_BRAND_MARK_SIZE,
                        PictureAnimation::StillFrame,
                        window,
                    ))
                    .size(length(COMPONENT_LINK_PREVIEW_BRAND_MARK_SIZE))
                    .object_fit(ObjectFit::Contain)
                    .with_fallback(move || {
                        with_type(div(), TYPE_BADGE)
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(ink)
                            .child(initial.clone())
                            .into_any_element()
                    }),
                )
                .into_any_element()
        }
        SiteMark::Seal {
            page_colour,
            site,
            icon: None,
        } => {
            let ink = page_colour.and_then(|page| {
                site_seal_ink_on(
                    page,
                    tokens.component_link_preview_seal_ink_dark >> 8,
                    tokens.component_link_preview_seal_ink_light >> 8,
                )
                .map(|ink| (page, ink))
            });
            let (fill, text) = match ink {
                Some((page, SiteSealInk::Dark)) => (
                    color((page << 8) | 0xFF),
                    tokens.component_link_preview_seal_ink_dark,
                ),
                Some((page, SiteSealInk::Light)) => (
                    color((page << 8) | 0xFF),
                    tokens.component_link_preview_seal_ink_light,
                ),
                None => (
                    color(tokens.component_link_preview_seal_fallback),
                    tokens.component_link_preview_seal_fallback_text,
                ),
            };
            with_type(round, TYPE_BADGE)
                .bg(fill)
                .text_color(color(text))
                .child(site_initial_of(&site))
                .into_any_element()
        }
    }
}

/// The hollowed fillet joining the tab's trailing side to the card's top edge, without a seam: a
/// ring of the card's colour around a quarter circle, clipped to its square, so whatever lies
/// behind the card (a hovered row) shows inside the curve.
fn fillet(background: Hsla) -> Div {
    let size = COMPONENT_MESSAGE_CARD_TAB_FILLET_SIZE;
    // Wide enough to reach the square's far corner, √2 × the radius from the centre.
    let ring = size / 2.0;
    div()
        .absolute()
        .left(relative(1.0))
        .bottom_0()
        .size(length(size))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .left(-length(ring))
                .top(-length(size + ring))
                .size(length(2.0 * (size + ring)))
                .rounded_full()
                .border(length(ring))
                .border_color(background),
        )
}

/// What a tabbed card shows in its tab.
pub(super) struct Tab {
    pub(super) mark: SiteMark,
    pub(super) site: String,
    /// Said after the site's name ("rust-lang/rust" after "GitHub").
    pub(super) detail: Option<String>,
    /// The mark as a link for the pointer (YouTube's, to the video, as its branding rules ask);
    /// the card's title is the link for keyboards and screen readers.
    pub(super) mark_link: Option<MarkLink>,
}

/// Where the tab's mark leads, and what its tooltip says.
pub(super) struct MarkLink {
    pub(super) id: ElementId,
    pub(super) url: String,
    pub(super) tooltip: SharedString,
}

/// The mark, a link for the pointer only when it has one.
fn linked_mark(mark: AnyElement, link: Option<MarkLink>) -> AnyElement {
    match link {
        None => mark,
        Some(MarkLink { id, url, tooltip }) => div()
            .id(id)
            .flex_none()
            .cursor_pointer()
            .tooltip(move |_, cx| Tooltip::view(tooltip.clone(), cx))
            .tooltip_show_delay(Tooltip::show_delay())
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                open_message_link(&url, cx);
            })
            .child(mark)
            .into_any_element(),
    }
}

/// A link card's frame: the site's tab over the raised card, `body` inside it. `background` is the
/// card's colour (a page lights it under the pointer); `body_padding` false lets the content set
/// its own (a video's poster). The caller makes the whole card a link when it is one.
pub(super) fn tabbed_card(
    id: ElementId,
    tab: Tab,
    background: Hsla,
    body: Div,
    window: &Window,
    cx: &App,
) -> Stateful<Div> {
    let tokens = theme(cx);
    let tab_radius = length(COMPONENT_MESSAGE_CARD_TAB_RADIUS);
    let card_radius = length(COMPONENT_MESSAGE_CARD_RADIUS);
    let name = with_type(div(), TYPE_BODY)
        .flex()
        .flex_wrap()
        .flex_1()
        .min_w_0()
        .gap_x(length(SPACE_2XS))
        .font_weight(gpui::FontWeight(f32::from(FONT_WEIGHT_BOLD)))
        .text_color(color(tokens.component_message_card_tab_text))
        .child(div().min_w_0().child(tab.site))
        .when_some(tab.detail, |name, detail| {
            name.child(
                div()
                    .text_color(color(tokens.component_message_card_tab_detail_text))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(detail),
            )
        });
    div()
        .id(id)
        .flex()
        .flex_col()
        .w_full()
        .mb(length(COMPONENT_MESSAGE_CARD_LIP_HEIGHT))
        .child(
            // The tab shrinks before the reserve does, so its name wraps inside it.
            div()
                .flex()
                .w_full()
                .child(
                    div()
                        .relative()
                        .flex()
                        .min_w_0()
                        .items_center()
                        .gap(length(COMPONENT_MESSAGE_CARD_TAB_GAP))
                        .pl(length(COMPONENT_MESSAGE_CARD_TAB_PADDING_START))
                        .pr(length(COMPONENT_MESSAGE_CARD_TAB_PADDING_END))
                        .pt(length(COMPONENT_MESSAGE_CARD_TAB_PADDING_TOP))
                        .pb(length(COMPONENT_MESSAGE_CARD_TAB_PADDING_BOTTOM))
                        .rounded_tl(tab_radius)
                        .rounded_tr(tab_radius)
                        .bg(background)
                        .child(linked_mark(site_mark(tab.mark, window, cx), tab.mark_link))
                        .child(name)
                        .child(fillet(background)),
                )
                .child(
                    div()
                        .flex_none()
                        .w(length(COMPONENT_MESSAGE_CARD_TAB_RESERVE)),
                ),
        )
        .child(
            body.w_full()
                .rounded_tr(card_radius)
                .rounded_b(card_radius)
                .bg(background)
                .shadow(lip_shadow(
                    color(tokens.component_message_card_lip),
                    COMPONENT_MESSAGE_CARD_LIP_HEIGHT,
                    window.rem_size(),
                )),
        )
}

/// The card's usual inner layout: padded rows.
pub(super) fn tabbed_body() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(length(COMPONENT_MESSAGE_CARD_GAP))
        .px(length(COMPONENT_MESSAGE_CARD_PADDING_INLINE))
        .py(length(COMPONENT_MESSAGE_CARD_PADDING_BLOCK))
}
