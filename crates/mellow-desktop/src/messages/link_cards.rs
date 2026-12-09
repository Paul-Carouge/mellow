//! Link cards (DESIGN.md 5.4, "Link cards", the web's `components/embeds/`, owner's validated
//! Soft Anime mockups 4B and 5C): every card wears the site's tab over the raised card
//! (`message_card`). A **page** shows its picture at the head, then its whole title (`PageCard`); a
//! **video** shows its poster with a large apricot play key, then its whole title, under the tab
//! "YouTube · channel" with YouTube's own mark (`VideoEmbed`). On the desktop a video plays in
//! its card (ADR-0063), or in the browser where it cannot yet.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, ElementId, FontWeight, Hsla, ImageSource,
    InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Transformation, Window, div,
    img, percentage, prelude::FluentBuilder as _,
};
use mellow_client_core::DownloadableFile;
use mellow_client_core::shared_logic::link_previews::{
    LinkPreviewLayout, YouTubeEmbed, clock_duration_label, duration_parts,
};
use mellow_protocol::{Attachment, LinkPreview};

use super::message_card::{MarkLink, SiteMark, Tab, tabbed_body, tabbed_card};
use super::rich_text::open_message_link;
use super::video_player::{VideoScreen, play_video};
use super::{picture_animation, picture_for_box};
use crate::attachment_audio::{
    AudioPlayback, attachment_audio_view, retry_youtube_video, toggle_attachment_audio,
};
use crate::components::{Button, IconButton};
use crate::components::{
    Tooltip, child_id, colour_transition, focus_ring, icon, is_focus_visible, lip_shadow,
    remembered_focus_handle, remembered_hover, with_type,
};
use crate::i18n::Strings;
use crate::interface_sounds::play_interface_sound;
use crate::media_viewer::{ViewerSet, open_media_viewer};
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_LINK_PREVIEW_ACTION_ICON_SIZE, COMPONENT_LINK_PREVIEW_GAP,
    COMPONENT_LINK_PREVIEW_MAX_WIDTH, COMPONENT_LINK_PREVIEW_PICTURE_MAX_HEIGHT,
    COMPONENT_LINK_PREVIEW_PLAY_BUTTON_ICON_SIZE, COMPONENT_LINK_PREVIEW_PLAY_BUTTON_LIP_HEIGHT,
    COMPONENT_LINK_PREVIEW_PLAY_BUTTON_SIZE, COMPONENT_LINK_PREVIEW_POSTER_RADIUS,
    COMPONENT_LINK_PREVIEW_SCREEN_PADDING, COMPONENT_LINK_PREVIEW_SHORT_PLAYER_MAX_HEIGHT,
    COMPONENT_LINK_PREVIEW_START_CHIP_INSET, COMPONENT_LINK_PREVIEW_START_CHIP_RADIUS,
    COMPONENT_LINK_PREVIEW_TEXT_GAP, COMPONENT_LINK_PREVIEW_THUMBNAIL_SIZE,
    COMPONENT_LINK_PREVIEW_VIDEO_PLAYER_WIDTH, COMPONENT_MESSAGE_CARD_INNER_RADIUS,
    COMPONENT_MESSAGE_CARD_PADDING_INLINE, COMPONENT_MESSAGE_CARD_RADIUS, RADIUS_XS,
    SIZE_FOCUS_RING_WIDTH, SIZE_HIT_DESKTOP_MIN, SPACE_2XS, SPACE_3XS, SPACE_XS, TYPE_BODY,
    TYPE_BODY_SM, TYPE_HEADING_MD, ThemeTokens,
};
use crate::theme::{color, length, theme};
use crate::youtube_video::{
    YouTubeFailure, plays_youtube_here, youtube_attachment, youtube_failure_of,
};
use mellow_client_core::interface_sounds::InterfaceSound;

/// A video's poster box, 16:9; a Short's, 9:16.
const VIDEO_ASPECT_RATIO: f32 = 16.0 / 9.0;
const SHORT_ASPECT_RATIO: f32 = 9.0 / 16.0;
/// The service's own name, as its mark says it: never translated.
const YOUTUBE_NAME: &str = "YouTube";
/// Groups the poster with its key, so the key shows the press anywhere on the poster.
const POSTER_GROUP: &str = "link-card-poster";

/// What one preview needs to draw itself.
pub(super) struct Shown<'a> {
    pub(super) id: ElementId,
    pub(super) preview: &'a LinkPreview,
    /// The page's `theme-color` when usable, `0xRRGGBB`, for the seal.
    pub(super) page_colour: Option<u32>,
    /// The title, else the site's host name: every card has its link.
    pub(super) title: SharedString,
    pub(super) picture: Option<DownloadableFile>,
    /// The site's icon for the tab (`LinkPreview::has_icon`).
    pub(super) icon: Option<DownloadableFile>,
}

// ---- Page cards ----

/// A provider card's frame (`EmbedCard.svelte`): the site's tab over the raised card, the kind's
/// content inside. `label` names the card for screen readers.
pub(super) fn link_frame(
    id: &ElementId,
    label: Option<SharedString>,
    tab: Tab,
    content: Vec<AnyElement>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let tokens = theme(cx);
    tabbed_card(
        child_id(id, "card"),
        tab,
        color(tokens.component_link_preview_background),
        tabbed_body().children(content),
        window,
        cx,
    )
    .when_some(label, |card, label| {
        card.role(Role::Group).aria_label(label)
    })
    .max_w(length(COMPONENT_LINK_PREVIEW_MAX_WIDTH))
    .into_any_element()
}

/// A description, whole: never cut.
pub(super) fn description(text: &str, tokens: &ThemeTokens) -> AnyElement {
    with_type(div(), TYPE_BODY)
        .text_color(color(tokens.component_link_preview_description_text))
        .child(text.to_owned())
        .into_any_element()
}

/// A preview's picture in a box of `width` × `height` token pixels, cropped to fill it; a
/// picture the instance cannot serve leaves the box's placeholder.
pub(super) fn picture(
    file: DownloadableFile,
    width: f32,
    height: f32,
    radius: f32,
    window: &mut Window,
    cx: &App,
) -> AnyElement {
    let tokens = theme(cx);
    let source = picture_for_box(file, width, height, picture_animation(cx), window);
    div()
        .flex_none()
        .w(length(width))
        .max_w_full()
        .aspect_ratio(width / height)
        .rounded(length(radius))
        .bg(color(tokens.component_link_preview_picture_placeholder))
        .child(
            // Rounded itself: a parent's rounding does not clip its children's corners.
            img(source)
                .size_full()
                .rounded(length(radius))
                .object_fit(ObjectFit::Cover)
                .with_fallback(|| div().into_any_element()),
        )
        .into_any_element()
}

/// The picture's width in the thumbnail square, never above its own pixels (`thumbnailWidth`).
pub(super) fn thumbnail_box(width: u32, height: u32) -> (f32, f32) {
    #[allow(clippy::cast_precision_loss)] // Picture sides are far below 2^24.
    let (width, height) = (width as f32, height as f32);
    let shown_width = COMPONENT_LINK_PREVIEW_THUMBNAIL_SIZE
        .min(COMPONENT_LINK_PREVIEW_THUMBNAIL_SIZE * width / height)
        .min(width);
    (shown_width, shown_width * height / width)
}

/// A banner across the card's width, never taller than `picture-max-height`: its height is the
/// one it takes at the card's widest, cropped to fill.
fn banner_height(width: u32, height: u32) -> f32 {
    #[allow(clippy::cast_precision_loss)] // Picture sides are far below 2^24.
    let (width, height) = (width as f32, height as f32);
    let inner_width =
        COMPONENT_LINK_PREVIEW_MAX_WIDTH - 2.0 * COMPONENT_MESSAGE_CARD_PADDING_INLINE;
    (inner_width.min(width) * height / width).min(COMPONENT_LINK_PREVIEW_PICTURE_MAX_HEIGHT)
}

/// The link's full address, shown before it opens.
pub(super) fn link_address_tooltip(
    url: &str,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView + 'static {
    let address = SharedString::from(url.to_owned());
    move |_, cx| Tooltip::view(address.clone(), cx)
}

/// A picture that repeats the title link for the pointer only (`tabindex="-1"`, `aria-hidden`).
pub(super) fn picture_link(url: &str, picture: AnyElement, id: ElementId) -> AnyElement {
    let url = url.to_owned();
    div()
        .id(id)
        .flex_none()
        .max_w_full()
        .cursor_pointer()
        .tooltip(link_address_tooltip(&url))
        .tooltip_show_delay(Tooltip::show_delay())
        .on_click(move |_, _, cx| open_message_link(&url, cx))
        .child(picture)
        .into_any_element()
}

/// A page (`PageCard.svelte`, the owner's choice P2, modified): the site's tab, the page's picture
/// at the head of the card (a banner across it, a smaller picture at its own size), then the whole
/// title; the description shows only when there is no picture. The whole card is the link and one
/// Tab stop; it lights up under the pointer, tab included.
#[allow(clippy::too_many_lines)] // One card's element tree, in the order it is drawn.
pub(super) fn page_card(
    shown: &Shown<'_>,
    site: &str,
    layout: LinkPreviewLayout,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let tokens = theme(cx);
    let preview = shown.preview;
    let card_id = child_id(&shown.id, "card");
    let focus = remembered_focus_handle(&card_id, window, cx);
    let hover = remembered_hover(&card_id, window, cx);
    let is_hovered = *hover.read(cx);
    let background = colour_transition(
        child_id(&card_id, "background"),
        color(if is_hovered {
            tokens.component_link_preview_card_background_hover
        } else {
            tokens.component_link_preview_background
        }),
        window,
        cx,
    );
    let image = shown.picture.zip(
        preview
            .image
            .filter(|image| image.width > 0 && image.height > 0),
    );
    let inner_radius = COMPONENT_MESSAGE_CARD_INNER_RADIUS;
    let head_picture = image.map(|(file, image)| {
        if layout == LinkPreviewLayout::LargePicture {
            let height = banner_height(image.width, image.height);
            #[allow(clippy::cast_precision_loss)] // Picture sides are far below 2^24.
            let width = height * image.width as f32 / image.height as f32;
            let source = picture_for_box(file, width, height, picture_animation(cx), window);
            div()
                .w_full()
                .h(length(height))
                .rounded(length(inner_radius))
                .bg(color(tokens.component_link_preview_picture_placeholder))
                .child(
                    img(source)
                        .size_full()
                        .rounded(length(inner_radius))
                        .object_fit(ObjectFit::Cover)
                        .with_fallback(|| div().into_any_element()),
                )
                .into_any_element()
        } else {
            let (width, height) = thumbnail_box(image.width, image.height);
            picture(file, width, height, inner_radius, window, cx)
        }
    });
    let has_picture = head_picture.is_some();
    let body = tabbed_body()
        .children(head_picture)
        .child(
            with_type(div(), TYPE_HEADING_MD)
                .text_color(color(tokens.component_link_preview_page_title_text))
                .when(is_hovered, gpui::Styled::underline)
                .child(shown.title.clone()),
        )
        .when_some(
            preview.description.as_ref().filter(|_| !has_picture),
            |body, text| body.child(description(text, tokens)),
        )
        .relative()
        .when(is_focus_visible(&focus, window), |body| {
            body.child(focus_ring(COMPONENT_MESSAGE_CARD_RADIUS, cx))
        });
    let url = preview.url.clone();
    tabbed_card(
        card_id,
        Tab {
            mark: SiteMark::Seal {
                page_colour: shown.page_colour,
                site: site.to_owned(),
                icon: shown.icon,
            },
            site: site.to_owned(),
            detail: None,
            mark_link: None,
        },
        background,
        body,
        window,
        cx,
    )
    .role(Role::Link)
    .aria_label(shown.title.clone())
    .track_focus(&focus)
    .max_w(length(COMPONENT_LINK_PREVIEW_MAX_WIDTH))
    .cursor_pointer()
    // The real address, as a browser's status bar shows it: the card's text is the page's own.
    .tooltip(link_address_tooltip(&url))
    .tooltip_show_delay(Tooltip::show_delay())
    .on_hover(move |is_hovered, _, cx| {
        hover.update(cx, |remembered, cx| {
            *remembered = *is_hovered;
            cx.notify();
        });
    })
    .on_click(move |_, _, cx| open_message_link(&url, cx))
    .into_any_element()
}

/// A title as a link of its own (provider cards, a video's title), opening the browser. Whole,
/// wrapping, never cut.
pub(super) fn title_link(
    id: ElementId,
    url: &str,
    title: SharedString,
    text: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let focus = remembered_focus_handle(&id, window, cx);
    let hover = remembered_hover(&id, window, cx);
    let is_hovered = *hover.read(cx);
    let url = url.to_owned();
    with_type(div(), TYPE_HEADING_MD)
        .id(id)
        .role(Role::Link)
        .aria_label(title.clone())
        .track_focus(&focus)
        .relative()
        .min_h(length(SIZE_HIT_DESKTOP_MIN))
        .rounded(length(RADIUS_XS))
        .text_color(text)
        .cursor_pointer()
        .when(is_hovered, gpui::Styled::underline)
        .tooltip(link_address_tooltip(&url))
        .tooltip_show_delay(Tooltip::show_delay())
        .on_hover(move |is_hovered, _, cx| {
            hover.update(cx, |remembered, cx| {
                *remembered = *is_hovered;
                cx.notify();
            });
        })
        .on_click(move |_, _, cx| open_message_link(&url, cx))
        .child(title)
        .when(is_focus_visible(&focus, window), |link| {
            link.child(focus_ring(RADIUS_XS, cx))
        })
        .into_any_element()
}

// ---- Screen cards ----

/// The play key's name, which says everything the chips show (DESIGN.md 5.4): "Play the YouTube
/// video: {title}, by {channel}, 14 minutes 48 seconds long, starting at…, in a playlist".
pub(super) fn play_key_label(
    strings: Strings,
    video: &YouTubeEmbed,
    title: &str,
    channel: Option<&str>,
    duration_seconds: Option<u32>,
) -> String {
    let words = strings.link_previews();
    let spoken = |seconds: u32| {
        let parts = duration_parts(seconds);
        words.spoken_duration(
            i64::from(parts.hours),
            i64::from(parts.minutes),
            i64::from(parts.seconds),
        )
    };
    let mut label = if video.is_short {
        words.play_you_tube_short(title)
    } else {
        words.play_you_tube_video(title)
    };
    if let Some(channel) = channel {
        label += &words.by_channel(channel);
    }
    if let Some(duration) = duration_seconds {
        label += &words.lasting(&spoken(duration));
    }
    if let Some(start) = video.start_seconds {
        label += &words.starting_at(&spoken(start));
    }
    if video.playlist_id.is_some() {
        label += words.in_playlist();
    }
    label
}

/// A chip on the poster (playlist, start, length): decorative, the key's name says it.
fn poster_chip(text: String, glyph: Option<IconName>, tokens: &ThemeTokens) -> gpui::Div {
    let tint = color(tokens.component_link_preview_start_chip_text);
    with_type(div(), TYPE_BODY_SM)
        .absolute()
        .flex()
        .items_center()
        .gap(length(SPACE_2XS))
        .px(length(SPACE_XS))
        .py(length(SPACE_3XS))
        .font_weight(FontWeight::BOLD)
        .rounded(length(COMPONENT_LINK_PREVIEW_START_CHIP_RADIUS))
        .bg(color(tokens.component_link_preview_start_chip_background))
        .text_color(tint)
        .children(glyph.map(|glyph| icon(glyph, COMPONENT_LINK_PREVIEW_ACTION_ICON_SIZE, tint)))
        .child(text)
}

/// The large apricot play key on its lip, lighter under the pointer or the focus, sinking onto
/// a thinner lip while the poster is pressed.
fn play_disc(id: &ElementId, is_lit: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let tokens = theme(cx);
    let fill = colour_transition(
        child_id(id, "fill"),
        color(if is_lit {
            tokens.component_link_preview_play_button_background_hover
        } else {
            tokens.component_link_preview_play_button_background
        }),
        window,
        cx,
    );
    let lip = color(tokens.component_link_preview_play_button_lip);
    let rem = window.rem_size();
    let pressed = color(tokens.component_link_preview_play_button_background_pressed);
    div()
        .id(child_id(id, "disc"))
        .size(length(COMPONENT_LINK_PREVIEW_PLAY_BUTTON_SIZE))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(fill)
        .shadow(lip_shadow(
            lip,
            COMPONENT_LINK_PREVIEW_PLAY_BUTTON_LIP_HEIGHT,
            rem,
        ))
        .group_active(POSTER_GROUP, move |style| style.bg(pressed))
        .child(icon(
            IconName::Play,
            COMPONENT_LINK_PREVIEW_PLAY_BUTTON_ICON_SIZE,
            color(tokens.component_link_preview_play_button_icon),
        ))
        .into_any_element()
}

/// One turn of the loading arc: calm enough to read as waiting, quick enough to read as alive.
const LOADING_ARC_TURN: Duration = Duration::from_millis(900);
/// The arc turns at most this often: smooth at its size, and light while YouTube answers.
const LOADING_ARC_FRAMES_PER_SECOND: f32 = 30.0;

/// What a card shows while YouTube is asked for the video's tracks, which takes a few seconds
/// (ADR-0063): the poster dimmed, a turning arc in the play key's place and "Loading the
/// video…", so a press is seen to have worked. The arc rests still under reduced motion (GPUI's
/// animations stop there); the words say it either way.
fn loading_cover(
    card_id: &ElementId,
    poster: Option<impl IntoElement>,
    screen_radius: gpui::Rems,
    strings: Strings,
    tokens: &ThemeTokens,
) -> AnyElement {
    let note: SharedString = strings.picture_viewer().loading_video().into();
    let arc = icon(
        IconName::CircleNotch,
        COMPONENT_LINK_PREVIEW_PLAY_BUTTON_ICON_SIZE,
        color(tokens.component_link_preview_play_button_icon),
    )
    .with_animation(
        child_id(card_id, "loading-arc"),
        Animation::new(LOADING_ARC_TURN)
            .repeat()
            .with_max_fps(LOADING_ARC_FRAMES_PER_SECOND),
        |arc, turn| arc.with_transformation(Transformation::rotate(percentage(turn))),
    );
    div()
        .debug_selector(|| "youtube-loading-cover".to_owned())
        .absolute()
        .inset_0()
        .children(poster)
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(length(SPACE_XS))
                // The screen's corners: square at the top start, under the tab.
                .rounded_tr(screen_radius)
                .rounded_b(screen_radius)
                .bg(color(tokens.component_link_preview_now_playing_scrim))
                .child(
                    div()
                        .size(length(COMPONENT_LINK_PREVIEW_PLAY_BUTTON_SIZE))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(color(tokens.component_link_preview_play_button_background))
                        .child(arc),
                )
                .child(
                    with_type(div(), TYPE_BODY_SM)
                        .text_color(color(tokens.color_media_text))
                        .child(note.clone()),
                )
                .child(crate::components::polite_live_region(
                    child_id(card_id, "loading-note"),
                    note,
                )),
        )
        .into_any_element()
}

/// The media viewer's set for a card's video: itself, under its channel's name.
fn youtube_viewer_set(attachment: &Attachment, channel: Option<&str>) -> ViewerSet {
    ViewerSet {
        media: std::rc::Rc::from([attachment.clone()]),
        author_name: channel.unwrap_or("YouTube").to_owned().into(),
        sent_at_unix_milliseconds: 0,
    }
}

/// A YouTube video or Short as a small screen (`VideoEmbed.svelte`): the instance's poster on the
/// media stage, fading into a band with the title, the channel and YouTube's mark. The poster is
/// the key: it plays the video in the Mellow player window, or brings that window forward while it
/// plays this video. Nothing comes from YouTube in this card.
#[allow(clippy::too_many_lines)] // One card's element tree, in the order it is drawn.
pub(super) fn screen_card(
    shown: &Shown<'_>,
    video: &YouTubeEmbed,
    channel: Option<&str>,
    duration_seconds: Option<u32>,
    strings: Strings,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let tokens = theme(cx);
    let preview = shown.preview;
    let words = strings.link_previews();
    // The video plays here (ADR-0063), or, where it cannot yet, in the browser.
    let attachment = plays_youtube_here()
        .then(|| youtube_attachment(&shown.id, &preview.url, video, &shown.title, cx));
    let playback = attachment
        .as_ref()
        .map(|attachment| attachment_audio_view(attachment.id, cx).playback);
    let is_on_screen = playback.is_some_and(|playback| {
        !matches!(
            playback,
            AudioPlayback::Idle | AudioPlayback::Stopped | AudioPlayback::CannotPlay
        )
    });
    let failure = (playback == Some(AudioPlayback::CannotPlay)).then(|| {
        attachment
            .as_ref()
            .and_then(|attachment| youtube_failure_of(attachment.id, cx))
            .unwrap_or(YouTubeFailure::CannotRead)
    });
    let key_label: SharedString =
        play_key_label(strings, video, &shown.title, channel, duration_seconds).into();
    let (box_width, aspect_ratio) = if video.is_short {
        (
            COMPONENT_LINK_PREVIEW_SHORT_PLAYER_MAX_HEIGHT * SHORT_ASPECT_RATIO,
            SHORT_ASPECT_RATIO,
        )
    } else {
        (
            COMPONENT_LINK_PREVIEW_VIDEO_PLAYER_WIDTH,
            VIDEO_ASPECT_RATIO,
        )
    };
    // The poster's corner under the tab stays square, as the tab runs into it.
    let inner_radius = length(COMPONENT_LINK_PREVIEW_POSTER_RADIUS);
    let poster_source = shown.picture.map(|file| {
        picture_for_box(
            file,
            box_width,
            box_width / aspect_ratio,
            picture_animation(cx),
            window,
        )
    });
    let poster_picture = |source: ImageSource| {
        // shortcut: GPUI cannot scale a picture inside its clip, so the poster does not grow to
        // `poster-hover-scale` under the pointer; add it once GPUI has element transforms.
        img(source)
            .absolute()
            .inset_0()
            .size_full()
            .rounded_tr(inner_radius)
            .rounded_b(inner_radius)
            .object_fit(ObjectFit::Cover)
            .with_fallback(|| div().into_any_element())
    };
    let poster = poster_source.clone().map(poster_picture);
    let key_id = child_id(&shown.id, "play");
    let focus = remembered_focus_handle(&key_id, window, cx);
    let hover = remembered_hover(&key_id, window, cx);
    let is_hovered = *hover.read(cx);
    let is_ring_shown = is_focus_visible(&focus, window);
    let is_lit = is_hovered || is_ring_shown;
    let centre = play_disc(&key_id, is_lit, window, cx);
    let inset = length(COMPONENT_LINK_PREVIEW_START_CHIP_INSET);
    let chips: Vec<gpui::Div> = {
        let mut chips = Vec::new();
        if video.playlist_id.is_some() {
            chips.push(
                poster_chip(
                    words.playlist().to_owned(),
                    Some(IconName::ListBullets),
                    tokens,
                )
                .left(inset)
                .top(inset),
            );
        }
        if let Some(start) = video.start_seconds {
            chips.push(
                poster_chip(words.starts_at(&clock_duration_label(start)), None, tokens)
                    .left(inset)
                    .bottom(inset),
            );
        }
        if let Some(duration) = duration_seconds {
            chips.push(
                poster_chip(clock_duration_label(duration), None, tokens)
                    .right(inset)
                    .bottom(inset),
            );
        }
        chips
    };
    let url = preview.url.clone();
    let played = attachment.clone().filter(|_| failure.is_none());
    // The poster key and "Try again" leave the tree once pressed: focus goes on to the screen
    // that takes their place, or a keyboard user would be dropped out of the list.
    let screen_id = child_id(&shown.id, "screen");
    let screen_focus = remembered_focus_handle(&screen_id, window, cx);
    let poster_hand_off = screen_focus.clone();
    let tooltip = key_label.clone();
    let poster_key = div()
        .id(key_id)
        .group(POSTER_GROUP)
        .role(Role::Button)
        .aria_label(key_label)
        .track_focus(&focus)
        .relative()
        .w_full()
        .aspect_ratio(aspect_ratio)
        .flex()
        .items_center()
        .justify_center()
        .rounded_tr(inner_radius)
        .rounded_b(inner_radius)
        .bg(color(tokens.component_link_preview_player_background))
        .cursor_pointer()
        .tooltip(move |_, cx| Tooltip::view(tooltip.clone(), cx))
        .tooltip_show_delay(Tooltip::show_delay())
        .on_hover(move |is_hovered, _, cx| {
            hover.update(cx, |remembered, cx| {
                *remembered = *is_hovered;
                cx.notify();
            });
        })
        // Enter or Space on the focused poster fire this too.
        .on_click(move |_, window, cx| match played.as_ref() {
            Some(played) => {
                play_interface_sound(InterfaceSound::Press, cx);
                poster_hand_off.focus(window, cx);
                toggle_attachment_audio(played, cx);
            }
            None => open_message_link(&url, cx),
        })
        .children(poster)
        .children(chips)
        .child(centre)
        .when(is_ring_shown, |poster| {
            // Inside the poster's edge, in the stage's own focus colour.
            poster.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_tr(inner_radius)
                    .rounded_b(inner_radius)
                    .border(length(SIZE_FOCUS_RING_WIDTH))
                    .border_color(color(tokens.component_link_preview_screen_focus_ring)),
            )
        });
    // Playing: the video's own screen takes the poster's place, its controls over it, as a
    // video attachment's; "Enlarge" (and F) open the media viewer on it.
    let screen = attachment
        .clone()
        .filter(|_| is_on_screen)
        .map(|attachment| {
            let set = youtube_viewer_set(&attachment, channel);
            let enlarged = attachment.clone();
            let opener = screen_focus.clone();
            let mut screen =
                VideoScreen::new(screen_id.clone(), attachment).track_focus(&screen_focus);
            if playback == Some(AudioPlayback::Loading) {
                screen = screen.loading_cover(loading_cover(
                    &shown.id,
                    poster_source.clone().map(poster_picture),
                    inner_radius,
                    strings,
                    tokens,
                ));
            }
            screen
                .on_fullscreen(None, move |window, cx| {
                    open_media_viewer(&set, enlarged.id, Some(opener.clone()), true, window, cx);
                    play_video(&enlarged, cx);
                })
                .w_full()
                .aspect_ratio(aspect_ratio)
                .rounded_tr(inner_radius)
                .rounded_b(inner_radius)
                .into_any_element()
        });
    let enlarge = attachment
        .clone()
        .filter(|_| is_on_screen)
        .map(|attachment| {
            let enlarge_id = child_id(&shown.id, "enlarge");
            let enlarge_focus = remembered_focus_handle(&enlarge_id, window, cx);
            let opener = enlarge_focus.clone();
            let set = youtube_viewer_set(&attachment, channel);
            IconButton::new(
                enlarge_id,
                IconName::CornersOut,
                strings.messages().enlarge_video(&shown.title),
            )
            .on_media_stage()
            .track_focus(&enlarge_focus)
            .on_click(move |window, cx| {
                open_media_viewer(&set, attachment.id, Some(opener.clone()), false, window, cx);
                play_video(&attachment, cx);
            })
            .into_any_element()
        });
    let title_row = div()
        .flex()
        .items_start()
        .gap(length(COMPONENT_LINK_PREVIEW_GAP))
        .px(length(COMPONENT_LINK_PREVIEW_TEXT_GAP))
        .child(div().flex_1().min_w_0().child(title_link(
            child_id(&shown.id, "title"),
            &preview.url,
            shown.title.clone(),
            color(tokens.component_link_preview_screen_title_text),
            window,
            cx,
        )))
        .children(enlarge);
    let unavailable = failure.map(|failure| {
        let desktop = strings.desktop();
        let note: SharedString = match failure {
            YouTubeFailure::RobotCheck => desktop.you_tube_robot_check(),
            YouTubeFailure::Private => desktop.you_tube_private(),
            YouTubeFailure::AgeRestricted => desktop.you_tube_age_restricted(),
            YouTubeFailure::Live => desktop.you_tube_live(),
            YouTubeFailure::Unavailable => desktop.you_tube_unavailable(),
            YouTubeFailure::CannotRead => desktop.you_tube_cannot_play(),
        }
        .into();
        let link = preview.url.clone();
        // Only a refusal that may pass is worth asking again: a private, age restricted, live
        // or removed video would fail the same way.
        let retried = attachment.clone().filter(|_| {
            matches!(
                failure,
                YouTubeFailure::CannotRead | YouTubeFailure::RobotCheck
            )
        });
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(length(SPACE_2XS))
            .child(
                with_type(div(), TYPE_BODY_SM)
                    .flex()
                    .items_center()
                    .gap(length(SPACE_2XS))
                    .text_color(color(tokens.component_link_preview_screen_error_text))
                    .child(icon(
                        IconName::WarningCircle,
                        COMPONENT_LINK_PREVIEW_ACTION_ICON_SIZE,
                        color(tokens.component_link_preview_screen_error_text),
                    ))
                    .child(note.clone())
                    .child(crate::components::polite_live_region(
                        child_id(&shown.id, "player-note"),
                        note,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(length(SPACE_XS))
                    .children(retried.map(|retried| {
                        let retry_hand_off = screen_focus.clone();
                        Button::new(
                            child_id(&shown.id, "retry-youtube"),
                            strings.common().try_again(),
                        )
                        .on_click(move |window, cx| {
                            retry_hand_off.focus(window, cx);
                            retry_youtube_video(&retried, cx);
                        })
                    }))
                    .child(
                        Button::new(
                            child_id(&shown.id, "open-on-youtube"),
                            desktop.you_tube_open_on_you_tube(),
                        )
                        .on_click(move |_, cx| open_message_link(&link, cx)),
                    ),
            )
    });
    let group_label: SharedString = match channel {
        Some(channel) => format!("{}, {channel}", shown.title).into(),
        None => shown.title.clone(),
    };
    let site = match channel {
        Some(channel) => format!("{YOUTUBE_NAME} · {channel}"),
        None => YOUTUBE_NAME.to_owned(),
    };
    let body = div()
        .flex()
        .flex_col()
        .gap(length(COMPONENT_LINK_PREVIEW_TEXT_GAP))
        // Padded all round: against the tab, the screen read as glued to it (owner, 2026-12-09).
        .p(length(COMPONENT_LINK_PREVIEW_SCREEN_PADDING))
        .child(screen.unwrap_or_else(|| poster_key.into_any_element()))
        .child(title_row)
        .children(unavailable);
    tabbed_card(
        child_id(&shown.id, "card"),
        Tab {
            mark: SiteMark::YouTube,
            site,
            detail: None,
            mark_link: Some(MarkLink {
                id: child_id(&shown.id, "mark"),
                url: preview.url.clone(),
                tooltip: words.open_on_you_tube(&shown.title).into(),
            }),
        },
        color(tokens.component_link_preview_screen_background),
        body,
        window,
        cx,
    )
    .role(Role::Group)
    .aria_label(group_label)
    .map(|card| {
        let width = box_width + 2.0 * COMPONENT_LINK_PREVIEW_SCREEN_PADDING;
        if video.is_short {
            card.w(length(width)).max_w_full()
        } else {
            card.max_w(length(width))
        }
    })
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use mellow_protocol::Snowflake;

    use super::*;
    use crate::i18n::Language;

    /// A card's screen as `screen_card` builds it: its loading cover only while loading.
    struct LoadingScreen {
        attachment: Attachment,
    }

    impl gpui::Render for LoadingScreen {
        fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
            let id = ElementId::from("card");
            let is_loading =
                attachment_audio_view(self.attachment.id, cx).playback == AudioPlayback::Loading;
            let mut screen = VideoScreen::new(child_id(&id, "screen"), self.attachment.clone());
            if is_loading {
                screen = screen.loading_cover(loading_cover(
                    &id,
                    None::<gpui::Div>,
                    length(0.0),
                    crate::i18n::strings(cx),
                    theme(cx),
                ));
            }
            div()
                .size_full()
                .child(screen.w(gpui::px(480.0)).h(gpui::px(270.0)))
        }
    }

    #[gpui::test]
    fn the_loading_cover_shows_while_the_video_loads_and_hides_the_controls(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(|cx| {
            cx.set_global(crate::theme::ActiveTheme::for_appearance(
                gpui::WindowAppearance::Dark,
            ));
            gpui_component::init(cx);
        });
        let attachment = Attachment {
            id: Snowflake::from_raw(11),
            file_name: "Sintel".to_owned(),
            content_type: crate::youtube_video::YOUTUBE_VIDEO_TYPE.to_owned(),
            size_bytes: 0,
            width: Some(16),
            height: Some(9),
        };
        let attachment_id = attachment.id;
        let (view, cx) = cx.add_window_view(|_, _| LoadingScreen { attachment });
        cx.run_until_parked();
        assert!(cx.debug_bounds("video-screen").is_some());
        assert!(cx.debug_bounds("youtube-loading-cover").is_none(), "idle");
        assert!(cx.debug_bounds("video-controls").is_some(), "idle controls");

        cx.update(|_, cx| crate::attachment_audio::pretend_fetching_for_tests(attachment_id, cx));
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("youtube-loading-cover").is_some(),
            "loading"
        );
        assert!(
            cx.debug_bounds("video-controls").is_none(),
            "the cover's words stand alone"
        );
    }

    fn video() -> YouTubeEmbed {
        YouTubeEmbed {
            video_id: "dQw4w9WgXcQ".to_owned(),
            playlist_id: None,
            start_seconds: None,
            is_short: false,
        }
    }

    #[test]
    fn a_thumbnail_fits_the_square_without_upscaling() {
        assert_eq!(thumbnail_box(64, 32), (64.0, 32.0));
        assert_eq!(thumbnail_box(400, 200), (80.0, 40.0));
        assert_eq!(thumbnail_box(200, 400), (40.0, 80.0));
    }

    #[test]
    fn the_play_key_says_everything_the_chips_show() {
        let english = Strings::new(Language::English);
        assert_eq!(
            play_key_label(english, &video(), "Sintel", None, None),
            "Play YouTube video: Sintel"
        );
        let full = YouTubeEmbed {
            start_seconds: Some(95),
            playlist_id: Some("PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI".to_owned()),
            ..video()
        };
        assert_eq!(
            play_key_label(english, &full, "Sintel", Some("Blender"), Some(888)),
            "Play YouTube video: Sintel, by Blender, 14 minutes 48 seconds long, \
             starting at 1 minute 35 seconds, in a playlist"
        );
        let short = YouTubeEmbed {
            is_short: true,
            ..video()
        };
        assert!(
            play_key_label(Strings::new(Language::French), &short, "Pli", None, None)
                .starts_with("Lire le Short YouTube")
        );
    }
}
