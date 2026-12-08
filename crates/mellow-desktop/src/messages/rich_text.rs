//! A line of message text (`MessageMarkdown.svelte`'s `inlines` snippet): Markdown's inline nodes
//! as one GPUI text with highlight runs, so it wraps as one paragraph. Mentions, code, spoilers and
//! search matches are coloured runs; links and spoilers are click ranges; a server emoji keeps
//! room with no-break spaces and its picture is painted over them, since GPUI text holds no
//! inline boxes. A mention is a pill painted under its words, its face over the room kept before
//! them, so the words keep the sentence's baseline and the line its height. The text joins the window's text selection (gpui-base's `TextSelection`, mounted by
//! the main window), so it can be selected with the pointer and copied.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, ElementId, Entity, FontStyle, FontWeight, GlobalElementId, HighlightStyle, Hitbox,
    Hsla, ImageSource, InspectorElementId, InteractiveText, IntoElement, LayoutId, Pixels,
    SharedString, StrikethroughStyle, StyledText, TextLayout, UnderlineStyle, Window, point, px,
    size,
};
use gpui_base::{TextSelectionHandle, TextSelectionRegistration, TextSelectionRun};
use mellow_client_core::DownloadableFile;
use mellow_client_core::shared_logic::custom_emoji::emoji_grapheme_ranges;
use mellow_client_core::shared_logic::format::display_name;
use mellow_client_core::shared_logic::markdown::{
    BlockNode, InlineNode, MarkdownList, safe_http_url,
};
use mellow_client_core::shared_logic::role_mentions::role_mention_label;
use mellow_protocol::{CustomEmoji, PublicUser};

use super::picture_for_box;
use crate::components::{AvatarPerson, Tooltip, avatar_tint};
use crate::i18n::Strings;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_CUSTOM_EMOJI_MISSING_BORDER_WIDTH, COMPONENT_CUSTOM_EMOJI_MISSING_RADIUS,
    COMPONENT_MENTION_CHIP_FACE_GAP_SHARE, COMPONENT_MENTION_CHIP_FACE_INSET_SHARE,
    COMPONENT_MENTION_CHIP_FACE_SHARE, COMPONENT_MENTION_CHIP_GEM_SHARE,
    COMPONENT_MENTION_CHIP_HEIGHT_SHARE, COMPONENT_MENTION_CHIP_ICON_SHARE,
    COMPONENT_MENTION_CHIP_LIFT, COMPONENT_MENTION_CHIP_LIP_HEIGHT,
    COMPONENT_MENTION_CHIP_PADDING_END_SHARE, COMPONENT_SERVER_SETTINGS_GEM_SHADE_RATIO,
    COMPONENT_SERVER_SETTINGS_GEM_SHINE_HEIGHT_RATIO,
    COMPONENT_SERVER_SETTINGS_GEM_SHINE_LEFT_RATIO, COMPONENT_SERVER_SETTINGS_GEM_SHINE_TOP_RATIO,
    COMPONENT_SERVER_SETTINGS_GEM_SHINE_WIDTH_RATIO, FONT_WEIGHT_BOLD, FONT_WEIGHT_SEMIBOLD,
    ThemeTokens,
};
use crate::theme::{MONOSPACE_FONT_FAMILY, color, length, theme};
use mellow_protocol::Snowflake;

/// What the room of a server emoji is made of: no-break spaces never wrap apart.
const PICTURE_ROOM_CHARACTER: char = '\u{00A0}';
/// Source Code Pro's advance is 600 of its 1000 units per em; the room is set in it so its width
/// is known before layout.
const MONOSPACE_ADVANCE_SHARE_OF_EM: f32 = 0.6;
/// The room a mention chip keeps before its words for its start and its face, in the monospace
/// font so its width is known before layout (1.8 em, at least the chip's 1.5625 em). The "@" is
/// drawn clear, so a copied mention still reads "@name".
const CHIP_FACE_ROOM: &str = "\u{00A0}\u{00A0}@";
/// The room after the words for the chip's end (0.6 em, at least its 0.5625 em).
const CHIP_END_ROOM: &str = "\u{00A0}";
/// The initial on a face is set at 40 % of it, as on `Avatar`.
const FACE_INITIAL_SHARE: f32 = 0.4;
/// A role colour of 0 means the role has none (the web's `NO_ROLE_COLOR`).
const NO_ROLE_COLOUR: u32 = 0;

/// What clicking a range of the text does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InlineAction {
    /// Only http and https addresses, checked again on click (`safe_http_url`).
    OpenLink(String),
    RevealSpoiler(u32),
    /// A mention chip: the person's profile modal on a click, their hover card on a rest
    /// (DESIGN.md §5.7.3).
    OpenProfile(Box<mellow_protocol::PublicUser>),
}

/// What sits at a mention chip's start, in the face's place.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ChipFace {
    Person(Box<PublicUser>),
    /// A role's colour as a round gem.
    Gem(Hsla),
    /// `@everyone`: the apricot disc with a speaker.
    Everyone,
}

/// A mention chip painted under its words (owner's validated mockup A, 2026-12-08).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InlineChip {
    /// The words, between the face's room and the end's.
    pub words: Range<usize>,
    pub face: ChipFace,
    pub background: Hsla,
    /// A mention of the reader stands on an apricot lip.
    pub lip: Option<Hsla>,
    /// A person's chip opens their card, and rises under the pointer.
    pub is_interactive: bool,
}

/// A server emoji's picture over its room in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InlinePicture {
    pub room: Range<usize>,
    pub emoji: CustomEmoji,
}

/// One paragraph's text and how its ranges look and behave.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct RichText {
    pub text: String,
    /// What a screen reader reads: hidden spoilers named, not read; server emoji by `:name:`;
    /// chips without their padding.
    pub accessible_text: String,
    pub highlights: Vec<(Range<usize>, HighlightStyle)>,
    pub monospace: Vec<Range<usize>>,
    pub actions: Vec<(Range<usize>, InlineAction)>,
    pub tooltips: Vec<(Range<usize>, SharedString)>,
    pub pictures: Vec<InlinePicture>,
    pub chips: Vec<InlineChip>,
    /// The emoji inside spoilers not revealed yet, with the bar's colour: a colour glyph ignores
    /// the text colour that hides the words, so the bar is painted again over them.
    pub covered_emoji: Vec<(Range<usize>, Hsla)>,
    /// Drawn but left out of a copied selection: "(edited)" after the last word, as the web
    /// client's `select-none` label (bug report, 2026-11-16).
    pub uncopied: Option<Range<usize>>,
}

/// Where the emoji are in each text inside a spoiler of a parsed body (they are covered while it
/// is hidden), found once per body rather than at every frame. Keyed by the text's address and
/// length in the body, which outlives this map.
#[derive(Debug, Default)]
pub(crate) struct EmojiRangesByText {
    ranges_by_text: HashMap<(usize, usize), Vec<Range<usize>>>,
}

impl EmojiRangesByText {
    pub fn of_blocks(blocks: &[BlockNode]) -> Self {
        let mut found = Self::default();
        for block in blocks {
            found.note_block(block);
        }
        found
    }

    fn note_block(&mut self, block: &BlockNode) {
        match block {
            BlockNode::Paragraph(children)
            | BlockNode::Heading { children, .. }
            | BlockNode::Subtext(children) => self.note_inlines(children, false),
            BlockNode::Quote(blocks) => blocks.iter().for_each(|block| self.note_block(block)),
            BlockNode::List(list) => self.note_list(list),
            BlockNode::CodeBlock { .. } => {}
        }
    }

    fn note_list(&mut self, list: &MarkdownList) {
        for item in &list.items {
            self.note_inlines(&item.children, false);
            item.sublists
                .iter()
                .for_each(|sublist| self.note_list(sublist));
        }
    }

    fn note_inlines(&mut self, nodes: &[InlineNode], is_in_spoiler: bool) {
        for node in nodes {
            match node {
                InlineNode::Text(text) | InlineNode::Match(text) | InlineNode::Code(text) => {
                    if is_in_spoiler {
                        self.ranges_by_text
                            .insert(Self::key(text), emoji_grapheme_ranges(text));
                    }
                }
                InlineNode::Spoiler { children, .. } => self.note_inlines(children, true),
                InlineNode::Strong(children)
                | InlineNode::Emphasis(children)
                | InlineNode::Underline(children)
                | InlineNode::Strikethrough(children)
                | InlineNode::Link { children, .. } => self.note_inlines(children, is_in_spoiler),
                InlineNode::Mention { .. }
                | InlineNode::RoleMention(_)
                | InlineNode::EveryoneMention(_)
                | InlineNode::CustomEmoji(_) => {}
            }
        }
    }

    fn key(text: &str) -> (usize, usize) {
        (text.as_ptr() as usize, text.len())
    }

    /// The emoji of `text` when it is one of the body's texts.
    fn of(&self, text: &str) -> Option<&[Range<usize>]> {
        self.ranges_by_text.get(&Self::key(text)).map(Vec::as_slice)
    }
}

/// What the text is drawn with.
#[derive(Clone, Copy)]
pub(crate) struct RichTextContext<'a> {
    pub tokens: &'static ThemeTokens,
    pub strings: Strings,
    pub revealed_spoilers: &'a HashSet<u32>,
    /// A server emoji's side as a share of the text's em: wider in jumbo messages' smaller ratio.
    pub picture_em: f32,
    /// The body's emoji, found once; texts outside it are searched as they come.
    pub emoji_ranges: Option<&'a EmojiRangesByText>,
    /// A chip naming the reader fills apricot.
    pub reader_id: Option<Snowflake>,
}

/// The style of the nodes being walked, inherited by their children.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent marks, as CSS sets them: any mix is valid"
)]
#[derive(Clone, Copy, Default)]
struct InlineStyle {
    weight: Option<u16>,
    is_italic: bool,
    is_underlined: bool,
    is_struck: bool,
    colour: Option<Hsla>,
    background: Option<Hsla>,
    is_monospace: bool,
    /// Inside a spoiler not revealed yet: invisible, and its links inactive.
    is_hidden: bool,
    /// Kept as room and copied, never drawn: a mention chip's "@" under its face.
    is_clear: bool,
}

impl InlineStyle {
    fn highlight(&self) -> Option<HighlightStyle> {
        let highlight = HighlightStyle {
            color: self.colour,
            font_weight: self.weight.map(|weight| FontWeight(f32::from(weight))),
            font_style: self.is_italic.then_some(FontStyle::Italic),
            background_color: self.background,
            underline: self.is_underlined.then(|| UnderlineStyle {
                thickness: px(1.0),
                color: None,
                wavy: false,
            }),
            strikethrough: self.is_struck.then(|| StrikethroughStyle {
                thickness: px(1.0),
                color: None,
            }),
            // A transparent colour would blend into the text's own; a full fade clears it.
            fade_out: self.is_clear.then_some(1.0),
        };
        (highlight != HighlightStyle::default()).then_some(highlight)
    }
}

/// `0xRRGGBB` as an opaque GPUI colour.
fn opaque(rgb: u32) -> Hsla {
    color((rgb << 8) | 0xFF)
}

impl RichText {
    pub fn from_inlines(nodes: &[InlineNode], context: RichTextContext<'_>) -> Self {
        let mut rich_text = Self::default();
        rich_text.push_nodes(nodes, InlineStyle::default(), context);
        rich_text
    }

    /// "(edited)" after the last word, with its tooltip.
    pub fn push_trailing(&mut self, text: &str, colour: Hsla, tooltip: SharedString) {
        let start = self.text.len();
        self.text.push(' ');
        self.accessible_text.push(' ');
        let range = self.push_text(
            text,
            InlineStyle {
                colour: Some(colour),
                ..InlineStyle::default()
            },
        );
        self.uncopied = Some(start..range.end);
        self.tooltips.push((range, tooltip));
    }

    fn push_text(&mut self, text: &str, style: InlineStyle) -> Range<usize> {
        self.push_run(text, text, style, None)
    }

    /// One of the body's texts, its emoji found beforehand when the context has them.
    fn push_body_text(
        &mut self,
        text: &str,
        style: InlineStyle,
        context: RichTextContext<'_>,
    ) -> Range<usize> {
        let emoji = context.emoji_ranges.and_then(|found| found.of(text));
        self.push_run(text, text, style, emoji)
    }

    /// `text` drawn, `spoken` read by a screen reader unless inside a hidden spoiler. Inside one,
    /// its emoji are covered with the bar: a colour glyph ignores the text's colour.
    fn push_run(
        &mut self,
        text: &str,
        spoken: &str,
        style: InlineStyle,
        known_emoji: Option<&[Range<usize>]>,
    ) -> Range<usize> {
        if !style.is_hidden {
            self.accessible_text.push_str(spoken);
        }
        let start = self.text.len();
        self.text.push_str(text);
        let range = start..self.text.len();
        if range.is_empty() {
            return range;
        }
        if style.is_hidden
            && let Some(bar) = style.background
        {
            let searched;
            let emoji_ranges = if let Some(known) = known_emoji {
                known
            } else {
                searched = emoji_grapheme_ranges(text);
                searched.as_slice()
            };
            for emoji in emoji_ranges {
                self.covered_emoji
                    .push((start + emoji.start..start + emoji.end, bar));
            }
        }
        self.push_highlight(range.clone(), style);
        if style.is_monospace {
            self.monospace.push(range.clone());
        }
        range
    }

    fn push_highlight(&mut self, range: Range<usize>, style: InlineStyle) {
        if !range.is_empty()
            && let Some(highlight) = style.highlight()
        {
            self.highlights.push((range, highlight));
        }
    }

    /// A mention chip: room for its face, `label` in bold and room for its end, read out as
    /// "mention of …". Painted only when it shows: in a hidden spoiler its room keeps the bar.
    /// Returns the whole chip's range.
    fn push_chip(
        &mut self,
        label: &str,
        face: ChipFace,
        is_reader: bool,
        style: InlineStyle,
        context: RichTextContext<'_>,
    ) -> Range<usize> {
        let tokens = context.tokens;
        let (background, ink, lip) = if is_reader {
            (
                color(tokens.component_mention_chip_background_self),
                color(tokens.component_mention_chip_text_self),
                Some(color(tokens.component_mention_chip_lip_self)),
            )
        } else {
            (
                color(tokens.component_mention_chip_background),
                color(tokens.component_mention_chip_text),
                None,
            )
        };
        let shown = |colour: Hsla| {
            if style.is_hidden {
                style
            } else {
                // Painted under the words: a run's own background would cover the pill.
                InlineStyle {
                    colour: Some(colour),
                    background: None,
                    ..style
                }
            }
        };
        let room = InlineStyle {
            is_monospace: true,
            is_clear: !style.is_hidden,
            ..shown(ink)
        };
        let spoken = context.strings.messages().mention_of(label);
        let start = self
            .push_run(CHIP_FACE_ROOM, &spoken, room, Some(&[]))
            .start;
        // No-break spaces: a chip never wraps apart.
        let words = self.push_run(
            &label.replace(' ', "\u{00A0}"),
            "",
            InlineStyle {
                weight: Some(FONT_WEIGHT_BOLD),
                ..shown(ink)
            },
            None,
        );
        let end = self.push_run(CHIP_END_ROOM, "", room, Some(&[])).end;
        if !style.is_hidden {
            self.chips.push(InlineChip {
                words,
                is_interactive: matches!(face, ChipFace::Person(_)),
                face,
                background,
                lip,
            });
        }
        start..end
    }

    #[allow(clippy::too_many_lines)] // One arm per node kind, as the web's snippet.
    fn push_nodes(
        &mut self,
        nodes: &[InlineNode],
        style: InlineStyle,
        context: RichTextContext<'_>,
    ) {
        let tokens = context.tokens;
        for node in nodes {
            match node {
                InlineNode::Text(text) => {
                    self.push_body_text(text, style, context);
                }
                InlineNode::Match(text) => {
                    let matched = if style.is_hidden {
                        style
                    } else {
                        InlineStyle {
                            background: Some(color(tokens.component_search_match_background)),
                            colour: Some(color(tokens.component_search_match_text)),
                            weight: Some(FONT_WEIGHT_SEMIBOLD),
                            ..style
                        }
                    };
                    self.push_body_text(text, matched, context);
                }
                InlineNode::Mention { user, .. } => {
                    let chip = self.push_chip(
                        display_name(user),
                        ChipFace::Person(Box::new(user.clone())),
                        context.reader_id == Some(user.id),
                        style,
                        context,
                    );
                    if !style.is_hidden {
                        self.actions
                            .push((chip, InlineAction::OpenProfile(Box::new(user.clone()))));
                    }
                }
                InlineNode::EveryoneMention(_) => {
                    self.push_chip(
                        context.strings.messages().everyone_mention_chip(),
                        ChipFace::Everyone,
                        false,
                        style,
                        context,
                    );
                }
                InlineNode::RoleMention(None) => {
                    let label =
                        role_mention_label(None, context.strings.messages().deleted_role_name());
                    self.push_text(&label, style);
                }
                InlineNode::RoleMention(Some(role)) => {
                    let gem = if role.color == NO_ROLE_COLOUR {
                        color(tokens.component_mention_chip_gem_neutral)
                    } else {
                        opaque(role.color)
                    };
                    self.push_chip(&role.name, ChipFace::Gem(gem), false, style, context);
                }
                InlineNode::Code(text) => {
                    let code = InlineStyle {
                        is_monospace: true,
                        background: (!style.is_hidden)
                            .then(|| color(tokens.component_message_code_background))
                            .or(style.background),
                        ..style
                    };
                    self.push_body_text(text, code, context);
                }
                InlineNode::CustomEmoji(emoji) => {
                    let room_length = picture_room_length(context.picture_em);
                    let room_text: String =
                        std::iter::repeat_n(PICTURE_ROOM_CHARACTER, room_length).collect();
                    let room = self.push_run(
                        &room_text,
                        &format!(":{}:", emoji.name),
                        InlineStyle {
                            is_monospace: true,
                            ..style
                        },
                        // No-break spaces: no emoji to look for.
                        Some(&[]),
                    );
                    if !style.is_hidden {
                        self.tooltips
                            .push((room.clone(), format!(":{}:", emoji.name).into()));
                        self.pictures.push(InlinePicture {
                            room,
                            emoji: emoji.clone(),
                        });
                    }
                }
                InlineNode::Strong(children) => self.push_nodes(
                    children,
                    InlineStyle {
                        weight: Some(FONT_WEIGHT_BOLD),
                        ..style
                    },
                    context,
                ),
                InlineNode::Emphasis(children) => self.push_nodes(
                    children,
                    InlineStyle {
                        is_italic: true,
                        ..style
                    },
                    context,
                ),
                InlineNode::Underline(children) => self.push_nodes(
                    children,
                    InlineStyle {
                        is_underlined: true,
                        ..style
                    },
                    context,
                ),
                InlineNode::Strikethrough(children) => self.push_nodes(
                    children,
                    InlineStyle {
                        is_struck: true,
                        ..style
                    },
                    context,
                ),
                InlineNode::Spoiler { id, children } => {
                    let start = self.text.len();
                    if context.revealed_spoilers.contains(id) || style.is_hidden {
                        let revealed = if style.is_hidden {
                            style
                        } else {
                            InlineStyle {
                                background: Some(color(
                                    tokens.component_message_spoiler_revealed_background,
                                )),
                                ..style
                            }
                        };
                        self.push_nodes(children, revealed, context);
                    } else {
                        self.accessible_text
                            .push_str(context.strings.messages().spoiler_hidden());
                        let hidden_colour = color(tokens.component_message_spoiler_background);
                        self.push_nodes(
                            children,
                            InlineStyle {
                                background: Some(hidden_colour),
                                // The text keeps its room but cannot be read: drawn in the bar's colour.
                                colour: Some(hidden_colour),
                                is_hidden: true,
                                ..style
                            },
                            context,
                        );
                        let range = start..self.text.len();
                        self.actions
                            .push((range.clone(), InlineAction::RevealSpoiler(*id)));
                        self.tooltips
                            .push((range, context.strings.messages().spoiler_hidden().into()));
                    }
                }
                InlineNode::Link { url, children, .. } => {
                    let start = self.text.len();
                    let link = if style.is_hidden {
                        style
                    } else {
                        InlineStyle {
                            colour: Some(color(tokens.color_text_link)),
                            ..style
                        }
                    };
                    self.push_nodes(children, link, context);
                    let range = start..self.text.len();
                    if !style.is_hidden && !range.is_empty() {
                        self.actions
                            .push((range.clone(), InlineAction::OpenLink(url.clone())));
                        // Always the parsed address: a lookalike host shows as punycode, and a native
                        // window has no status bar to show it.
                        self.tooltips.push((range, url.clone().into()));
                    }
                }
            }
        }
    }
}

/// How many monospace no-break spaces hold a picture `picture_em` ems wide.
fn picture_room_length(picture_em: f32) -> usize {
    // A small positive count of characters: the cast cannot truncate.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let length = (picture_em / MONOSPACE_ADVANCE_SHARE_OF_EM).ceil().max(1.0) as usize;
    length
}

/// Opens an address from a message in the OS browser, only if it is http or https.
pub(crate) fn open_message_link(url: &str, cx: &App) {
    if let Some(url) = safe_http_url(url) {
        cx.open_url(&url);
    }
}

/// The text as an element: GPUI's interactive text, plus the server emoji painted over their room.
pub(crate) struct RichTextElement {
    text: InteractiveText,
    /// What the layout draws, for the selection to measure and copy.
    drawn_text: SharedString,
    /// Where this text comes in reading order among the selectable texts of the window.
    selection_order: u64,
    selection_colour: Hsla,
    accessible_text: String,
    layout: TextLayout,
    /// Each server emoji's room in the text and its picture's id.
    pictures: Vec<(Range<usize>, Snowflake)>,
    covered_emoji: Vec<(Range<usize>, Hsla)>,
    uncopied: Option<Range<usize>>,
    picture_side: f32,
    missing_border: Hsla,
    chips: Vec<InlineChip>,
    /// The mention chips' ranges and people, for their hover cards.
    mentions: Rc<[(Range<usize>, mellow_protocol::PublicUser)]>,
    mention_hover: Option<MentionHover>,
}

/// Which mention chip of a text the pointer rests on, and where it is drawn: kept with the
/// message's body while it is drawn, so a hover card waiting for a mention gone with its message
/// never opens (`profile_surfaces`).
#[derive(Clone)]
pub(crate) struct MentionHover {
    pub anchor: Entity<Option<Bounds<Pixels>>>,
    /// The text of the body (its number) and the chip in it under the pointer.
    pub hovered: Entity<Option<(usize, usize)>>,
    /// This text's number in its body.
    pub text_index: usize,
}

impl RichTextElement {
    /// `picture_side` is the token size of a server emoji here (inline or jumbo).
    pub fn new(
        id: ElementId,
        rich_text: RichText,
        picture_side: f32,
        revealed_spoilers: Option<Entity<HashSet<u32>>>,
        tokens: &ThemeTokens,
    ) -> Self {
        let RichText {
            text,
            accessible_text,
            highlights,
            monospace,
            actions,
            tooltips,
            pictures,
            chips,
            covered_emoji,
            uncopied,
        } = rich_text;
        let drawn_text = SharedString::from(text);
        let styled = StyledText::new(drawn_text.clone())
            .with_highlights(highlights)
            .with_font_family_overrides(
                monospace
                    .into_iter()
                    .map(|range| (range, SharedString::new_static(MONOSPACE_FONT_FAMILY))),
            );
        let layout = styled.layout().clone();
        let mentions: Rc<[(Range<usize>, mellow_protocol::PublicUser)]> = actions
            .iter()
            .filter_map(|(range, action)| match action {
                InlineAction::OpenProfile(user) => Some((range.clone(), (**user).clone())),
                _ => None,
            })
            .collect();
        let (ranges, actions): (Vec<_>, Vec<_>) = actions.into_iter().unzip();
        let tooltips: Rc<[(Range<usize>, SharedString)]> = tooltips.into();
        let mut interactive = InteractiveText::new(id, styled);
        // shortcut: links inside a message open with the pointer only. GPUI 0.3.11's
        // `InteractiveText` gives its click ranges no focus stop and no AccessKit node, and GPUI
        // text holds no inline boxes for gpui-base's focusable `Link`; keyboard users reach the
        // address through Copy text. Add focus stops per range (Tab through the focused message's
        // links) when GPUI or gpui-component offers them.
        if !ranges.is_empty() {
            let actions: Arc<[InlineAction]> = actions.into();
            interactive =
                interactive.on_click(ranges, move |index, window, cx| match actions.get(index) {
                    // A link or a spoiler takes the click: a clickable ancestor (a search
                    // result) must not act on it too.
                    Some(InlineAction::OpenLink(url)) => {
                        cx.stop_propagation();
                        open_message_link(url, cx);
                    }
                    Some(InlineAction::OpenProfile(user)) => {
                        cx.stop_propagation();
                        crate::profile_surfaces::open_profile_modal(
                            (**user).clone(),
                            None,
                            window,
                            cx,
                        );
                    }
                    Some(InlineAction::RevealSpoiler(id)) => {
                        cx.stop_propagation();
                        if let Some(revealed) = &revealed_spoilers {
                            revealed.update(cx, |revealed, cx| {
                                revealed.insert(*id);
                                cx.notify();
                            });
                        }
                    }
                    None => {}
                });
        }
        if !tooltips.is_empty() {
            interactive = interactive.tooltip(move |index, _, cx| {
                tooltips
                    .iter()
                    .find(|(range, _)| range.contains(&index))
                    .map(|(_, label)| Tooltip::view(label.clone(), cx))
            });
        }
        let pictures = pictures
            .into_iter()
            .map(|picture| (picture.room, picture.emoji.id))
            .collect();
        Self {
            text: interactive,
            drawn_text,
            selection_order: 0,
            selection_colour: color(tokens.component_message_selection_background),
            accessible_text,
            layout,
            pictures,
            covered_emoji,
            uncopied,
            picture_side,
            missing_border: color(tokens.component_custom_emoji_missing_border),
            chips,
            mentions,
            mention_hover: None,
        }
    }

    /// Where its mention chips keep their hover state (the body's, `MessageMarkdown`).
    #[must_use]
    pub fn mention_hover(mut self, mention_hover: Option<MentionHover>) -> Self {
        self.mention_hover = mention_hover;
        self
    }

    /// The pointer moved: entering a mention chip asks for its hover card, leaving it (or the
    /// window) lets it go. GPUI's `InteractiveText` says nothing when the pointer leaves the text,
    /// so this listens to the window's moves itself. The hovered chip's place follows each frame.
    fn follow_mention_hover(&self, hitbox: &Hitbox, window: &mut Window, cx: &mut App) {
        let Some(hover) = self.mention_hover.clone() else {
            return;
        };
        if self.mentions.is_empty() {
            return;
        }
        let mentions = Rc::clone(&self.mentions);
        let layout = self.layout.clone();
        let chip_bounds = move |range: &Range<usize>| {
            let start = layout.position_for_index(range.start)?;
            let line_height = layout.line_height();
            let end_x = layout
                .position_for_index(range.end)
                .filter(|end| end.y == start.y)
                .map_or(start.x + line_height, |end| end.x);
            Some(Bounds::new(start, size(end_x - start.x, line_height)))
        };
        let trigger_for = {
            let mentions = Rc::clone(&mentions);
            let anchor = hover.anchor.downgrade();
            move |mention: usize| {
                mentions.get(mention).map(|(_, user)| {
                    crate::profile_surfaces::ProfileHoverTrigger {
                        user: user.clone(),
                        placement: crate::profile_surfaces::HoverCardPlacement::Below,
                        anchor: anchor.clone(),
                        column: None,
                        opener: None,
                    }
                })
            }
        };
        // The text may have moved under a still pointer (a scroll, new messages).
        if let Some((text_index, mention)) = *hover.hovered.read(cx)
            && text_index == hover.text_index
            && let Some(bounds) = mentions
                .get(mention)
                .and_then(|(range, _)| chip_bounds(range))
        {
            hover.anchor.update(cx, |anchor, _| *anchor = Some(bounds));
        }
        // Moves to `here` (`None`: off this text's chips).
        let follow = Rc::new({
            let hover = hover.clone();
            move |here: Option<usize>, cx: &mut App| {
                let shown = *hover.hovered.read(cx);
                let mine = shown
                    .filter(|(text_index, _)| *text_index == hover.text_index)
                    .map(|(_, mention)| mention);
                // Another text of the body owns the pointer: only the text it left lets go.
                if here == mine || (here.is_none() && mine.is_none()) {
                    return;
                }
                hover.hovered.update(cx, |hovered, _| {
                    *hovered = here.map(|here| (hover.text_index, here));
                });
                if let Some(left) = mine.and_then(&trigger_for) {
                    crate::profile_surfaces::leave_profile_trigger(&left, cx);
                }
                let Some(mention) = here else {
                    return;
                };
                if let Some(bounds) = mentions
                    .get(mention)
                    .and_then(|(range, _)| chip_bounds(range))
                {
                    hover.anchor.update(cx, |anchor, _| *anchor = Some(bounds));
                }
                if let Some(entered) = trigger_for(mention) {
                    crate::profile_surfaces::enter_profile_trigger(entered, cx);
                }
            }
        });
        let ranges: Rc<[Range<usize>]> = self
            .mentions
            .iter()
            .map(|(range, _)| range.clone())
            .collect();
        let text_layout = self.layout.clone();
        let hitbox = hitbox.clone();
        let on_move = Rc::clone(&follow);
        window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, window, cx| {
            if phase != gpui::DispatchPhase::Bubble {
                return;
            }
            let index = hitbox
                .is_hovered(window)
                .then(|| text_layout.index_for_position(event.position).ok())
                .flatten();
            let here =
                index.and_then(|index| ranges.iter().position(|range| range.contains(&index)));
            on_move(here, cx);
        });
        window.on_mouse_event(move |_: &gpui::MouseExitEvent, phase, _, cx| {
            if phase == gpui::DispatchPhase::Bubble {
                follow(None, cx);
            }
        });
    }

    /// Places this text in reading order among the window's selectable texts, so a selection
    /// dragged across messages takes the ones between.
    #[must_use]
    pub fn selection_order(mut self, order: u64) -> Self {
        self.selection_order = order;
        self
    }

    /// The selected part of the text, washed line by line (gpui-base's `SelectableText`).
    fn paint_selection(
        &self,
        handle: &TextSelectionHandle,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let run = TextSelectionRun::new(self.drawn_text.clone(), self.layout.clone(), bounds)
            .with_document_order(self.selection_order);
        let projection = handle.update_runs(&[run], cx);
        if let Some(uncopied) = &self.uncopied {
            let copied: String = projection
                .ranges()
                .iter()
                .flatten()
                .filter_map(|range| {
                    self.drawn_text
                        .get(range.start..range.end.min(uncopied.start).max(range.start))
                })
                .collect();
            handle.copy_with(move |_| copied.clone(), cx);
        }
        let line_height = self.layout.line_height();
        for range in projection.ranges().iter().flatten() {
            let (Some(start), Some(end)) = (
                self.layout.position_for_index(range.start),
                self.layout.position_for_index(range.end),
            ) else {
                continue;
            };
            for quad in selection_quads(start, end, bounds, line_height) {
                window.paint_quad(gpui::fill(quad, self.selection_colour));
            }
        }
    }

    /// The person chip the pointer rests on, counted among this text's person chips.
    fn hovered_mention(&self, cx: &App) -> Option<usize> {
        let hover = self.mention_hover.as_ref()?;
        let (text_index, mention) = (*hover.hovered.read(cx))?;
        (text_index == hover.text_index).then_some(mention)
    }

    /// The mention chips under their words: the pill (risen on its lip under the pointer, for a
    /// person), then the face over the room kept before the words. Sizes are shares of the text's
    /// size, so chips follow the chat's font size.
    /// `are_faces` paints the faces, over the text, after the pills were painted under it.
    fn paint_chips(
        &self,
        bounds: Bounds<Pixels>,
        are_faces: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.chips.is_empty() {
            return;
        }
        let tokens = theme(cx);
        let em = window.text_style().font_size.to_pixels(window.rem_size());
        let line_height = self.layout.line_height();
        let hover_rise = if cx.reduce_motion() {
            px(0.0)
        } else {
            length(COMPONENT_MENTION_CHIP_LIFT).to_pixels(window.rem_size())
        };
        let lip_height = length(COMPONENT_MENTION_CHIP_LIP_HEIGHT).to_pixels(window.rem_size());
        let hovered = self.hovered_mention(cx);
        let mut person_index = 0;
        for chip in &self.chips {
            let is_hovered = chip.is_interactive && hovered == Some(person_index);
            if chip.is_interactive {
                person_index += 1;
            }
            let (Some(room_start), Some(start), Some(end)) = (
                self.layout
                    .position_for_index(chip.words.start - CHIP_FACE_ROOM.len()),
                self.layout.position_for_index(chip.words.start),
                self.layout.position_for_index(chip.words.end),
            ) else {
                continue;
            };
            // shortcut: a name wider than the whole line breaks inside it and shows as bold words
            // without a pill; paint one pill per line if people choose such names.
            if start.y != end.y || room_start.y != start.y {
                continue;
            }
            let height = em * COMPONENT_MENTION_CHIP_HEIGHT_SHARE;
            let rise = if is_hovered { hover_rise } else { px(0.0) };
            let top = start.y + (line_height - height) / 2.0 - rise;
            // The chip starts where its room does, right after the sentence's space; the room is
            // a little wider than the face and its gaps, and the face shares the rest each side.
            let left = room_start.x.max(bounds.left());
            let room_left_over = (start.x
                - left
                - em * (COMPONENT_MENTION_CHIP_FACE_INSET_SHARE
                    + COMPONENT_MENTION_CHIP_FACE_SHARE
                    + COMPONENT_MENTION_CHIP_FACE_GAP_SHARE))
                .max(px(0.0));
            let right = end.x + em * COMPONENT_MENTION_CHIP_PADDING_END_SHARE;
            let pill = Bounds::from_corners(point(left, top), point(right, top + height));
            if !are_faces {
                let radius = height / 2.0;
                let lip = chip
                    .lip
                    .or_else(|| is_hovered.then(|| color(tokens.component_mention_chip_lip)));
                if let Some(lip) = lip {
                    let mut under = pill;
                    under.origin.y += lip_height + rise;
                    window.paint_quad(gpui::fill(under, lip).corner_radii(radius));
                }
                window.paint_quad(gpui::fill(pill, chip.background).corner_radii(radius));
                continue;
            }
            let face_side = em * COMPONENT_MENTION_CHIP_FACE_SHARE;
            let face = Bounds::new(
                point(
                    left + em * COMPONENT_MENTION_CHIP_FACE_INSET_SHARE + room_left_over / 2.0,
                    top + (height - face_side) / 2.0,
                ),
                size(face_side, face_side),
            );
            match &chip.face {
                ChipFace::Person(user) => paint_person_face(user, face, tokens, window, cx),
                ChipFace::Gem(colour) => paint_gem(*colour, face, em, tokens, window),
                ChipFace::Everyone => {
                    window.paint_quad(
                        gpui::fill(face, color(tokens.component_mention_chip_disc))
                            .corner_radii(face_side / 2.0),
                    );
                    let icon_side = em * COMPONENT_MENTION_CHIP_ICON_SHARE;
                    let icon = Bounds::new(
                        face.center() - point(icon_side / 2.0, icon_side / 2.0),
                        size(icon_side, icon_side),
                    );
                    // Only fails for a window without an atlas, which draws nothing anyway.
                    let _ = window.paint_svg(
                        icon,
                        IconName::SpeakerHigh.asset_path().into(),
                        None,
                        gpui::TransformationMatrix::unit(),
                        color(tokens.component_mention_chip_disc_icon),
                        cx,
                    );
                }
            }
        }
    }

    /// The spoiler bar again over the colour emoji it hides, after the text is drawn.
    fn paint_spoiler_covers(&self, window: &mut Window) {
        let line_height = self.layout.line_height();
        for (emoji, bar) in &self.covered_emoji {
            let (Some(start), Some(end)) = (
                self.layout.position_for_index(emoji.start),
                self.layout.position_for_index(emoji.end),
            ) else {
                continue;
            };
            // An emoji never wraps; at a line's end its end may read as the next line's start.
            let width = if end.y == start.y {
                end.x - start.x
            } else {
                line_height
            };
            window.paint_quad(gpui::fill(
                Bounds::new(start, size(width, line_height)),
                *bar,
            ));
        }
    }

    fn paint_pictures(&self, window: &mut Window, cx: &mut App) {
        let side = length(self.picture_side).to_pixels(window.rem_size());
        let line_height = self.layout.line_height();
        // Custom emoji play by themselves (`CustomEmojiImage.svelte`); the picture store hands
        // over the frame due now and draws the view again for the next one.
        let animation = super::picture_animation(cx);
        for (room, emoji_id) in &self.pictures {
            let source = picture_for_box(
                DownloadableFile::Icon(*emoji_id),
                self.picture_side,
                self.picture_side,
                animation,
                window,
            );
            let (Some(start), Some(end)) = (
                self.layout.position_for_index(room.start),
                self.layout.position_for_index(room.end),
            ) else {
                continue;
            };
            // The room never wraps; at a line's end its end may read as the next line's start.
            let room_width = if end.y == start.y {
                end.x - start.x
            } else {
                side
            };
            let bounds = Bounds::new(
                point(
                    start.x + (room_width - side) / 2.0,
                    start.y + (line_height - side) / 2.0,
                ),
                size(side, side),
            );
            let picture = match &source {
                ImageSource::Custom(load) => load(window, cx),
                _ => None,
            };
            match picture {
                Some(Ok(picture)) => {
                    // Only fails for a window without an atlas, which draws nothing anyway.
                    let _ = window.paint_image(
                        bounds,
                        bounds,
                        gpui::Corners::default(),
                        picture,
                        0,
                        false,
                    );
                }
                Some(Err(_)) => window.paint_quad(
                    gpui::outline(bounds, self.missing_border, gpui::BorderStyle::Solid)
                        .corner_radii(
                            length(COMPONENT_CUSTOM_EMOJI_MISSING_RADIUS)
                                .to_pixels(window.rem_size()),
                        )
                        .border_widths(
                            length(COMPONENT_CUSTOM_EMOJI_MISSING_BORDER_WIDTH)
                                .to_pixels(window.rem_size()),
                        ),
                ),
                // Still loading: the room stays empty, as an image without its bytes yet.
                None => {}
            }
        }
    }
}

/// A person's face in a chip: their picture, or their initial on their own tint while it loads or
/// when they have none (`Avatar`).
fn paint_person_face(
    user: &PublicUser,
    face: Bounds<Pixels>,
    tokens: &ThemeTokens,
    window: &mut Window,
    cx: &mut App,
) {
    let side = face.size.width;
    let picture = user.avatar.and_then(|avatar| {
        let source = crate::shell::profile_picture(
            avatar,
            f32::from(side) / f32::from(window.rem_size())
                * crate::theme::PIXELS_PER_REM_AT_DEFAULT_ZOOM,
            false,
            window,
            cx,
        );
        match source {
            ImageSource::Custom(load) => load(window, cx).and_then(Result::ok),
            _ => None,
        }
    });
    if let Some(picture) = picture {
        // Only fails for a window without an atlas, which draws nothing anyway.
        let _ = window.paint_image(
            face,
            face,
            gpui::Corners::all(side / 2.0),
            picture,
            0,
            false,
        );
        return;
    }
    let person = AvatarPerson::from_user(user, None);
    window.paint_quad(
        gpui::fill(face, avatar_tint(tokens, person.tint_number)).corner_radii(side / 2.0),
    );
    let mut style = window.text_style();
    style.font_weight = FontWeight(f32::from(FONT_WEIGHT_SEMIBOLD));
    style.color = color(tokens.color_avatar_initial);
    let initial = person.initial;
    let run = style.to_run(initial.len());
    let shaped = window
        .text_system()
        .shape_line(initial, side * FACE_INITIAL_SHARE, &[run], None);
    let _ = shaped.paint(
        point(face.center().x - shaped.width / 2.0, face.top()),
        side,
        gpui::TextAlign::Left,
        None,
        window,
        cx,
    );
}

/// A role's colour as a round gem centred on the face's place (`settings_parts::gem`): a shaded
/// rim at the bottom and a small shine.
fn paint_gem(
    fill: Hsla,
    face: Bounds<Pixels>,
    em: Pixels,
    tokens: &ThemeTokens,
    window: &mut Window,
) {
    let side = em * COMPONENT_MENTION_CHIP_GEM_SHARE;
    let gem = Bounds::new(
        face.center() - point(side / 2.0, side / 2.0),
        size(side, side),
    );
    let rim = side * COMPONENT_SERVER_SETTINGS_GEM_SHADE_RATIO;
    window.paint_quad(gpui::fill(gem, fill).corner_radii(side / 2.0));
    window.paint_quad(
        gpui::fill(gem, color(tokens.component_mention_chip_gem_shade)).corner_radii(side / 2.0),
    );
    let lifted = Bounds::new(
        gem.origin + point(rim / 2.0, px(0.0)),
        size(side - rim, side - rim),
    );
    window.paint_quad(gpui::fill(lifted, fill).corner_radii((side - rim) / 2.0));
    let shine = Bounds::new(
        gem.origin
            + point(
                side * COMPONENT_SERVER_SETTINGS_GEM_SHINE_LEFT_RATIO,
                side * COMPONENT_SERVER_SETTINGS_GEM_SHINE_TOP_RATIO,
            ),
        size(
            side * COMPONENT_SERVER_SETTINGS_GEM_SHINE_WIDTH_RATIO,
            side * COMPONENT_SERVER_SETTINGS_GEM_SHINE_HEIGHT_RATIO,
        ),
    );
    window.paint_quad(
        gpui::fill(shine, color(tokens.component_mention_chip_gem_shine))
            .corner_radii(shine.size.height / 2.0),
    );
}

/// The boxes a selection from `start` to `end` covers: the rest of the first line, the whole lines
/// between, and the start of the last.
fn selection_quads(
    start: gpui::Point<Pixels>,
    end: gpui::Point<Pixels>,
    bounds: Bounds<Pixels>,
    line_height: Pixels,
) -> Vec<Bounds<Pixels>> {
    if start.y == end.y {
        return vec![Bounds::from_corners(
            start,
            point(end.x, end.y + line_height),
        )];
    }
    let mut quads = vec![Bounds::from_corners(
        start,
        point(bounds.right(), start.y + line_height),
    )];
    if end.y > start.y + line_height {
        quads.push(Bounds::from_corners(
            point(bounds.left(), start.y + line_height),
            point(bounds.right(), end.y),
        ));
    }
    quads.push(Bounds::from_corners(
        point(bounds.left(), end.y),
        point(end.x, end.y + line_height),
    ));
    quads
}

impl IntoElement for RichTextElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl gpui::Element for RichTextElement {
    type RequestLayoutState = TextSelectionHandle;
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        self.text.id()
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn a11y_role(&self) -> Option<gpui::Role> {
        self.text.a11y_role()
    }

    fn write_a11y_info(&self, node: &mut gpui::accesskit::Node) {
        // Not `InteractiveText`'s: its value is the drawn text, hidden spoilers included.
        node.set_value(self.accessible_text.clone());
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        // Kept across frames with the element, as `SelectableText` keeps its own.
        let handle = match id {
            Some(id) => window.with_element_state(id, |kept: Option<TextSelectionHandle>, _| {
                let handle =
                    kept.unwrap_or_else(|| TextSelectionHandle::new(self.drawn_text.clone(), cx));
                (handle.clone(), handle)
            }),
            // Never for a message text, which always has an id; it would only lose its selection.
            None => TextSelectionHandle::new(self.drawn_text.clone(), cx),
        };
        let (layout_id, ()) = self.text.request_layout(id, inspector_id, window, cx);
        (layout_id, handle)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        handle: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let hitbox = self
            .text
            .prepaint(id, inspector_id, bounds, &mut (), window, cx);
        let registration = TextSelectionRegistration::new(hitbox.clone(), bounds)
            .with_document_order(self.selection_order)
            .with_text_bounds(vec![bounds])
            .with_rendered_element(handle, window, cx);
        handle.register(registration, window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        handle: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.paint_chips(bounds, false, window, cx);
        self.paint_selection(handle, bounds, window, cx);
        self.text
            .paint(id, inspector_id, bounds, &mut (), hitbox, window, cx);
        self.paint_chips(bounds, true, window, cx);
        self.follow_mention_hover(hitbox, window, cx);
        self.paint_spoiler_covers(window);
        self.paint_pictures(window, cx);
    }
}

impl std::fmt::Debug for RichTextElement {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RichTextElement")
            .field("pictures", &self.pictures.len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use mellow_protocol::{Permissions, Role, Snowflake};

    use super::*;
    use crate::i18n::Language;
    use crate::theme::tokens::{
        COMPONENT_CUSTOM_EMOJI_INLINE_SIZE, COMPONENT_CUSTOM_EMOJI_JUMBO_SIZE, DARK_THEME,
        TYPE_MESSAGE,
    };

    fn context(revealed: &HashSet<u32>) -> RichTextContext<'_> {
        RichTextContext {
            tokens: &DARK_THEME,
            strings: Strings::new(Language::English),
            revealed_spoilers: revealed,
            picture_em: COMPONENT_CUSTOM_EMOJI_INLINE_SIZE / TYPE_MESSAGE.font_size,
            emoji_ranges: None,
            reader_id: None,
        }
    }

    fn text(value: &str) -> InlineNode {
        InlineNode::Text(value.to_owned())
    }

    #[test]
    fn a_bodys_emoji_found_beforehand_are_the_ones_covered() {
        let blocks = vec![BlockNode::Paragraph(vec![InlineNode::Spoiler {
            id: 1,
            children: vec![text("Salut 😐 "), InlineNode::Strong(vec![text("❤️")])],
        }])];
        let found = EmojiRangesByText::of_blocks(&blocks);
        let BlockNode::Paragraph(children) = &blocks[0] else {
            unreachable!("a paragraph was built above");
        };
        let revealed = HashSet::new();
        let with_found = RichText::from_inlines(
            children,
            RichTextContext {
                emoji_ranges: Some(&found),
                ..context(&revealed)
            },
        );
        let searched = RichText::from_inlines(children, context(&revealed));
        assert_eq!(with_found, searched);
        assert_eq!(with_found.covered_emoji.len(), 2, "😐 and ❤️");
    }

    #[test]
    fn a_hidden_spoiler_covers_its_colour_emoji_with_the_bar_and_a_revealed_one_does_not() {
        let spoiler = InlineNode::Spoiler {
            id: 1,
            children: vec![text("😂 la chute")],
        };
        let bar = color(DARK_THEME.component_message_spoiler_background);
        let hidden =
            RichText::from_inlines(&[text("Avant "), spoiler.clone()], context(&HashSet::new()));
        let covered: Vec<(&str, Hsla)> = hidden
            .covered_emoji
            .iter()
            .map(|(range, colour)| (&hidden.text[range.clone()], *colour))
            .collect();
        assert_eq!(covered, [("😂", bar)]);

        let revealed = HashSet::from([1]);
        let shown = RichText::from_inlines(&[text("Avant "), spoiler], context(&revealed));
        assert!(
            shown.covered_emoji.is_empty(),
            "a revealed spoiler shows its emoji"
        );
    }

    #[test]
    fn emoji_take_the_style_of_their_text() {
        let revealed = HashSet::new();
        let rich = RichText::from_inlines(
            &[text("Salut 😐 "), InlineNode::Strong(vec![text("❤️ fort")])],
            context(&revealed),
        );
        let runs: Vec<(&str, Option<FontWeight>)> = rich
            .highlights
            .iter()
            .map(|(range, highlight)| (&rich.text[range.clone()], highlight.font_weight))
            .collect();
        assert_eq!(
            runs,
            [("❤️ fort", Some(FontWeight(f32::from(FONT_WEIGHT_BOLD))))]
        );
    }

    #[test]
    fn formatting_becomes_ordered_runs_over_one_text() {
        let revealed = HashSet::new();
        let rich = RichText::from_inlines(
            &[
                text("a "),
                InlineNode::Strong(vec![
                    text("bold "),
                    InlineNode::Emphasis(vec![text("both")]),
                ]),
                text(" "),
                InlineNode::Code("x()".into()),
            ],
            context(&revealed),
        );
        assert_eq!(rich.text, "a bold both x()");
        let ranges: Vec<_> = rich
            .highlights
            .iter()
            .map(|(range, _)| range.clone())
            .collect();
        assert_eq!(ranges, vec![2..7, 7..11, 12..15]);
        assert!(ranges.windows(2).all(|pair| pair[0].end <= pair[1].start));
        assert_eq!(rich.highlights[1].1.font_style, Some(FontStyle::Italic));
        assert_eq!(
            rich.highlights[1].1.font_weight,
            Some(FontWeight(f32::from(FONT_WEIGHT_BOLD)))
        );
        assert_eq!(rich.monospace, vec![12..15]);
    }

    #[test]
    fn a_hidden_spoiler_hides_its_text_and_deactivates_its_links_until_revealed() {
        let spoiler = [InlineNode::Spoiler {
            id: 0,
            children: vec![InlineNode::Link {
                url: "https://example.com/".into(),
                is_masked: false,
                children: vec![text("example.com")],
            }],
        }];
        let hidden = RichText::from_inlines(&spoiler, context(&HashSet::new()));
        assert_eq!(
            hidden.actions,
            vec![(0..11, InlineAction::RevealSpoiler(0))]
        );
        let bar = color(DARK_THEME.component_message_spoiler_background);
        assert_eq!(hidden.highlights[0].1.color, Some(bar));

        let revealed = HashSet::from([0]);
        let shown = RichText::from_inlines(&spoiler, context(&revealed));
        assert_eq!(
            shown.actions,
            vec![(0..11, InlineAction::OpenLink("https://example.com/".into()))]
        );
        assert_eq!(
            shown.highlights[0].1.color,
            Some(color(DARK_THEME.color_text_link))
        );
    }

    #[test]
    fn every_link_shows_its_real_destination() {
        let rich = RichText::from_inlines(
            &[
                InlineNode::Link {
                    url: "https://example.com/".into(),
                    is_masked: true,
                    children: vec![text("docs")],
                },
                text(" "),
                InlineNode::Link {
                    url: "https://example.org/".into(),
                    is_masked: false,
                    children: vec![text("example.org")],
                },
            ],
            context(&HashSet::new()),
        );
        assert_eq!(
            rich.tooltips,
            vec![
                (0..4, "https://example.com/".into()),
                (5..16, "https://example.org/".into())
            ]
        );
        // A lookalike host's address is its punycode form, the one the browser opens.
        let lookalike = safe_http_url("https://\u{430}pple.com/login").expect("an http address");
        assert!(lookalike.contains("xn--"), "{lookalike}");
    }

    #[test]
    fn screen_readers_skip_hidden_spoilers_and_name_server_emoji() {
        let emoji = CustomEmoji {
            id: Snowflake::from_raw(500),
            name: "party".into(),
            is_animated: false,
        };
        let nodes = [
            text("hi "),
            InlineNode::EveryoneMention("@everyone".into()),
            text(" "),
            InlineNode::CustomEmoji(emoji),
            text(" "),
            InlineNode::Spoiler {
                id: 0,
                children: vec![text("the ending")],
            },
        ];
        let strings = Strings::new(Language::English);
        let hidden = RichText::from_inlines(&nodes, context(&HashSet::new()));
        assert_eq!(
            hidden.accessible_text,
            format!(
                "hi {} :party: {}",
                strings.messages().mention_of("everyone"),
                strings.messages().spoiler_hidden()
            )
        );
        let revealed = HashSet::from([0]);
        let shown = RichText::from_inlines(&nodes, context(&revealed));
        assert_eq!(
            shown.accessible_text,
            "hi mention of everyone :party: the ending"
        );
    }

    #[test]
    fn a_server_emoji_keeps_room_for_its_picture_and_is_named_by_its_tooltip() {
        let emoji = CustomEmoji {
            id: Snowflake::from_raw(500),
            name: "party".into(),
            is_animated: false,
        };
        let rich = RichText::from_inlines(
            &[text("hi "), InlineNode::CustomEmoji(emoji.clone())],
            context(&HashSet::new()),
        );
        let room = 3..rich.text.len();
        assert!(
            rich.text[room.clone()]
                .chars()
                .all(|character| character == PICTURE_ROOM_CHARACTER)
        );
        // The room is at least as wide as the picture, in the monospace font's advances.
        let room_characters =
            u16::try_from(rich.text[room.clone()].chars().count()).expect("a short room in a test");
        let room_em = f32::from(room_characters) * MONOSPACE_ADVANCE_SHARE_OF_EM;
        assert!(room_em >= COMPONENT_CUSTOM_EMOJI_INLINE_SIZE / TYPE_MESSAGE.font_size);
        assert_eq!(
            rich.pictures,
            vec![InlinePicture {
                room: room.clone(),
                emoji
            }]
        );
        assert_eq!(rich.monospace, vec![room.clone()]);
        assert_eq!(rich.tooltips, vec![(room, ":party:".into())]);
        assert!(
            picture_room_length(
                COMPONENT_CUSTOM_EMOJI_JUMBO_SIZE / COMPONENT_CUSTOM_EMOJI_JUMBO_SIZE
            ) >= 2
        );
    }

    #[test]
    fn role_mentions_are_chips_with_the_role_colour_gem_or_plain_when_deleted() {
        let role = Role {
            id: Snowflake::from_raw(7),
            name: "Mods".into(),
            color: 0x004F_B39A,
            position: 1,
            permissions: Permissions::empty(),
            is_displayed_separately: false,
            is_mentionable: true,
            icon: None,
            unicode_emoji: None,
        };
        let rich = RichText::from_inlines(
            &[
                InlineNode::RoleMention(Some(role)),
                text(" "),
                InlineNode::RoleMention(None),
            ],
            context(&HashSet::new()),
        );
        assert!(
            rich.text
                .starts_with(&format!("{CHIP_FACE_ROOM}Mods{CHIP_END_ROOM}"))
        );
        assert!(rich.text.ends_with("@deleted-role"));
        assert_eq!(rich.chips.len(), 1, "the deleted role is plain text");
        assert_eq!(rich.chips[0].face, ChipFace::Gem(opaque(0x004F_B39A)));
        assert_eq!(&rich.text[rich.chips[0].words.clone()], "Mods");
        assert!(!rich.chips[0].is_interactive);
    }

    #[test]
    fn a_person_chip_shows_their_name_opens_their_card_and_fills_apricot_for_the_reader() {
        let ana = PublicUser {
            id: Snowflake::from_raw(3),
            username: "ana lou".into(),
            display_name: "ana lou".into(),
            avatar: None,
            banner: None,
        };
        let mention = InlineNode::Mention {
            text: "@ana lou".into(),
            user: ana.clone(),
        };
        let revealed = HashSet::new();
        let read_by_others =
            RichText::from_inlines(&[text("hi "), mention.clone()], context(&revealed));
        let chip = &read_by_others.chips[0];
        // No-break spaces: the chip never wraps apart.
        assert_eq!(&read_by_others.text[chip.words.clone()], "ana\u{00A0}lou");
        assert_eq!(chip.face, ChipFace::Person(Box::new(ana.clone())));
        assert!(chip.is_interactive && chip.lip.is_none());
        assert_eq!(read_by_others.accessible_text, "hi mention of ana lou");
        assert_eq!(
            read_by_others.actions,
            vec![(
                3..read_by_others.text.len(),
                InlineAction::OpenProfile(Box::new(ana.clone()))
            )]
        );
        // The room is wide enough for the chip's start and face, the end's for its padding.
        let room_em = |room: &str| {
            u16::try_from(room.chars().count()).map_or(0.0, f32::from)
                * MONOSPACE_ADVANCE_SHARE_OF_EM
        };
        assert!(
            room_em(CHIP_FACE_ROOM)
                >= COMPONENT_MENTION_CHIP_FACE_INSET_SHARE
                    + COMPONENT_MENTION_CHIP_FACE_SHARE
                    + COMPONENT_MENTION_CHIP_FACE_GAP_SHARE
        );
        assert!(room_em(CHIP_END_ROOM) >= COMPONENT_MENTION_CHIP_PADDING_END_SHARE);

        let read_by_ana = RichText::from_inlines(
            &[mention],
            RichTextContext {
                reader_id: Some(ana.id),
                ..context(&revealed)
            },
        );
        assert_eq!(
            read_by_ana.chips[0].background,
            color(DARK_THEME.component_mention_chip_background_self)
        );
        assert!(read_by_ana.chips[0].lip.is_some());
    }

    #[test]
    fn only_http_and_https_links_open() {
        assert_eq!(safe_http_url("javascript:alert(1)"), None);
        assert_eq!(safe_http_url("file:///etc/passwd"), None);
        assert!(safe_http_url("https://example.com").is_some());
    }

    /// Two message texts in reading order under the window's selection layer.
    struct TwoTexts;

    impl gpui::Render for TwoTexts {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            use gpui::{ParentElement as _, Styled as _};
            let text = |id: &'static str, value: &str, order: u64| {
                RichTextElement::new(
                    id.into(),
                    RichText {
                        text: value.to_owned(),
                        accessible_text: value.to_owned(),
                        ..RichText::default()
                    },
                    COMPONENT_CUSTOM_EMOJI_INLINE_SIZE,
                    None,
                    &DARK_THEME,
                )
                .selection_order(order)
            };
            gpui::div()
                .size_full()
                .child(gpui_base::TextSelectionLayer)
                .child(
                    gpui::div()
                        .w(px(240.))
                        .h(px(32.))
                        .child(text("first", "alpha beta", 0)),
                )
                .child(
                    gpui::div()
                        .w(px(240.))
                        .h(px(32.))
                        .child(text("second", "gamma", 1)),
                )
        }
    }

    #[gpui::test]
    fn message_text_can_be_selected_across_messages_with_the_pointer(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::{Modifiers, MouseButton};
        cx.update(gpui_component::init);
        let (_, cx) = cx.add_window_view(|_, _| TwoTexts);
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });
        cx.simulate_mouse_down(
            point(px(1.), px(12.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.simulate_mouse_move(
            point(px(230.), px(44.)),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        cx.simulate_mouse_up(
            point(px(230.), px(44.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.update(|window, cx| {
            let _ = window.draw(cx);
            assert_eq!(
                gpui_base::TextSelection::selected_text(window, cx),
                "alpha beta\ngamma"
            );
        });
    }

    /// An edited message's text under the window's selection layer.
    struct EditedText;

    impl gpui::Render for EditedText {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            use gpui::{ParentElement as _, Styled as _};
            let mut rich_text = RichText {
                text: "alpha beta".to_owned(),
                accessible_text: "alpha beta".to_owned(),
                ..RichText::default()
            };
            rich_text.push_trailing("(edited)", gpui::black(), "Edited".into());
            gpui::div()
                .size_full()
                .child(gpui_base::TextSelectionLayer)
                .child(
                    gpui::div()
                        .w(px(400.))
                        .h(px(32.))
                        .child(RichTextElement::new(
                            "edited".into(),
                            rich_text,
                            COMPONENT_CUSTOM_EMOJI_INLINE_SIZE,
                            None,
                            &DARK_THEME,
                        )),
                )
        }
    }

    #[gpui::test]
    fn a_selection_copies_an_edited_message_without_its_edited_label(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::{Modifiers, MouseButton};
        cx.update(gpui_component::init);
        let (_, cx) = cx.add_window_view(|_, _| EditedText);
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });
        cx.simulate_mouse_down(
            point(px(1.), px(12.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.simulate_mouse_move(
            point(px(398.), px(12.)),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        cx.simulate_mouse_up(
            point(px(398.), px(12.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.update(|window, cx| {
            let _ = window.draw(cx);
            assert_eq!(
                gpui_base::TextSelection::selected_text(window, cx),
                "alpha beta"
            );
        });
    }

    /// A spoiler under the selection layer: a click still acts on its range.
    struct SpoilerText(Entity<HashSet<u32>>);

    impl gpui::Render for SpoilerText {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            use gpui::{ParentElement as _, Styled as _};
            let element = RichTextElement::new(
                "spoiler".into(),
                RichText {
                    text: "secret".to_owned(),
                    accessible_text: String::new(),
                    actions: vec![(0..6, InlineAction::RevealSpoiler(1))],
                    ..RichText::default()
                },
                COMPONENT_CUSTOM_EMOJI_INLINE_SIZE,
                Some(self.0.clone()),
                &DARK_THEME,
            );
            gpui::div()
                .size_full()
                .child(gpui_base::TextSelectionLayer)
                .child(gpui::div().w(px(240.)).h(px(32.)).child(element))
        }
    }

    #[gpui::test]
    fn a_click_on_a_range_still_acts_with_text_selection_on(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let revealed = gpui::AppContext::new(cx, |_| HashSet::new());
        let view_revealed = revealed.clone();
        let (_, cx) = cx.add_window_view(move |_, _| SpoilerText(view_revealed));
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });
        cx.simulate_click(point(px(4.), px(12.)), gpui::Modifiers::default());
        assert!(revealed.read_with(cx, |revealed, _| revealed.contains(&1)));
    }
}
