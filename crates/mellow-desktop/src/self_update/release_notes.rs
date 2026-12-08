//! The release notes the update window shows: the CHANGELOG section of the ready version, as the
//! release workflow writes and signs it (`mellow-<version>-release-notes.md`). Only plain text
//! reaches the interface: headings, bullets and inline markdown are read, never rendered.

/// Bounds against a malformed file. Items past them are left out whole, never cut: the window
/// shows no shortened text (DESIGN.md, owner's rule), and a long list scrolls.
const MAXIMUM_SECTIONS: usize = 12;
const MAXIMUM_ITEMS: usize = 60;
const MAXIMUM_TEXT_CHARACTERS: usize = 1_200;

/// The notes of one release: its name, its sentence and its bullets, grouped by heading.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReleaseNotes {
    /// The release's name: the bold words opening its first paragraph (`**Clear Voice.** …`),
    /// which apps before it show at the start of the summary.
    pub name: Option<String>,
    /// The first paragraph, before any heading or bullet.
    pub summary: Option<String>,
    pub sections: Vec<ReleaseNotesSection>,
}

/// A `###` heading (Added, Changed, Fixed…) and its bullets; `None` for bullets before any.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReleaseNotesSection {
    pub heading: Option<String>,
    pub items: Vec<String>,
}

impl ReleaseNotes {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && self.summary.is_none() && self.sections.is_empty()
    }
}

/// Reads a CHANGELOG section. Never fails: what cannot be read is left out.
#[must_use]
pub fn parse_release_notes(markdown: &str) -> ReleaseNotes {
    let mut notes = ReleaseNotes::default();
    let mut summary_lines: Vec<&str> = Vec::new();
    let mut is_summary_done = false;
    let mut item_count = 0;
    // The bullet being read: continuation lines join it.
    let mut item: Option<String> = None;
    let mut sections: Vec<ReleaseNotesSection> = Vec::new();

    for line in markdown.lines() {
        let trimmed = line.trim();
        let bullet = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "));
        if trimmed.starts_with('#') || bullet.is_some() || trimmed.is_empty() {
            finish_item(&mut item, &mut sections, &mut item_count);
        }
        if let Some(heading) = trimmed.strip_prefix("###") {
            is_summary_done = true;
            let heading = plain_text(heading.trim_start_matches('#'));
            sections.push(ReleaseNotesSection {
                heading: (!heading.is_empty()).then_some(heading),
                items: Vec::new(),
            });
        } else if trimmed.starts_with('#') {
            // The version's own `##` heading, or a stray title: not shown.
            is_summary_done |= !summary_lines.is_empty();
        } else if let Some(text) = bullet {
            is_summary_done = true;
            item = Some(text.to_owned());
        } else if trimmed.is_empty() {
            is_summary_done |= !summary_lines.is_empty();
        } else if let Some(item) = item.as_mut() {
            item.push(' ');
            item.push_str(trimmed);
        } else if !is_summary_done {
            summary_lines.push(trimmed);
        }
    }
    finish_item(&mut item, &mut sections, &mut item_count);

    let summary = summary_lines.join(" ");
    let (name, summary) = split_release_name(&summary);
    notes.name = name;
    notes.summary = Some(plain_text(summary))
        .filter(|summary| !summary.is_empty() && is_within_bounds(summary));
    notes.sections = sections
        .into_iter()
        .filter(|section| !section.items.is_empty())
        .take(MAXIMUM_SECTIONS)
        .collect();
    notes
}

/// The longest name a release may show as the window's title; a longer one stays in the summary.
const MAXIMUM_NAME_CHARACTERS: usize = 60;

/// `**Clear Voice.** The rest` as the name (`Clear Voice`) and the rest of the paragraph; the
/// whole paragraph when it opens with no bold words, or with too many.
fn split_release_name(paragraph: &str) -> (Option<String>, &str) {
    let Some((bold, rest)) = paragraph
        .strip_prefix("**")
        .and_then(|after| after.split_once("**"))
    else {
        return (None, paragraph);
    };
    let name = plain_text(bold)
        .trim_end_matches(['.', ':', '!', ' '])
        .to_owned();
    if name.is_empty() || name.chars().count() > MAXIMUM_NAME_CHARACTERS {
        return (None, paragraph);
    }
    (
        Some(name),
        rest.trim_start_matches([' ', ':', '—', '-']).trim_start(),
    )
}

/// Adds the bullet read so far to the last section, within the bounds.
fn finish_item(
    item: &mut Option<String>,
    sections: &mut Vec<ReleaseNotesSection>,
    item_count: &mut usize,
) {
    let Some(text) = item.take().map(|text| plain_text(&text)) else {
        return;
    };
    if text.is_empty() || !is_within_bounds(&text) || *item_count >= MAXIMUM_ITEMS {
        return;
    }
    if sections.is_empty() {
        sections.push(ReleaseNotesSection::default());
    }
    if let Some(section) = sections.last_mut() {
        section.items.push(text);
        *item_count += 1;
    }
}

fn is_within_bounds(text: &str) -> bool {
    text.chars().count() <= MAXIMUM_TEXT_CHARACTERS
}

/// Inline markdown as plain text: `**`, `__` and backticks dropped, a link's text kept without
/// its address, control characters (bidirectional overrides among them) turned into spaces.
#[must_use]
pub fn plain_text(markdown: &str) -> String {
    let mut text = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some(character) = rest.chars().next() {
        if let Some((link_text, after)) = link_at(rest) {
            text.push_str(link_text);
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix("**").or_else(|| rest.strip_prefix("__")) {
            rest = after;
            continue;
        }
        rest = &rest[character.len_utf8()..];
        match character {
            '`' => {}
            character if is_hidden_or_control(character) => text.push(' '),
            character => text.push(character),
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `[text](address)` at the start of `markdown`: the text, and what follows the link.
fn link_at(markdown: &str) -> Option<(&str, &str)> {
    let inside = markdown.strip_prefix('[')?;
    let text_end = inside.find("](")?;
    let text = &inside[..text_end];
    if text.contains('[') {
        return None;
    }
    let address_and_rest = &inside[text_end + 2..];
    // Addresses may hold balanced parentheses (Wikipedia's).
    let mut depth = 1_usize;
    for (index, character) in address_and_rest.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some((text, &address_and_rest[index + 1..]));
        }
    }
    None
}

/// Control characters and the format characters that reorder or hide text.
fn is_hidden_or_control(character: char) -> bool {
    character.is_control()
        || matches!(
            character,
            '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}'
        )
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    #[test]
    fn a_changelog_section_gives_its_summary_and_its_bullets_under_their_headings() {
        let notes = parse_release_notes(
            "A fix for the Linux desktop app.\nOn two lines.\n\nA second paragraph.\n\n\
             ### Added\n- Desktop: a **new** profile card\n- Calls show their `length`\n  \
             and an invitation.\n\n### Fixed\n* Pasting a [screenshot](https://example.com/x)\n",
        );
        assert_eq!(
            notes.summary.as_deref(),
            Some("A fix for the Linux desktop app. On two lines.")
        );
        assert_eq!(
            notes.sections,
            vec![
                ReleaseNotesSection {
                    heading: Some("Added".into()),
                    items: vec![
                        "Desktop: a new profile card".into(),
                        "Calls show their length and an invitation.".into(),
                    ],
                },
                ReleaseNotesSection {
                    heading: Some("Fixed".into()),
                    items: vec!["Pasting a screenshot".into()],
                },
            ]
        );
    }

    #[test]
    fn a_release_is_named_by_the_bold_words_opening_its_summary() {
        let notes = parse_release_notes(
            "**Clear Voice.** A clearer voice in calls.

- x",
        );
        assert_eq!(notes.name.as_deref(), Some("Clear Voice"));
        assert_eq!(notes.summary.as_deref(), Some("A clearer voice in calls."));
        let unnamed = parse_release_notes("A fix with **bold** words.");
        assert_eq!(unnamed.name, None);
        assert_eq!(unnamed.summary.as_deref(), Some("A fix with bold words."));
        let too_long = format!("**{}** Rest.", "N".repeat(61));
        assert_eq!(parse_release_notes(&too_long).name, None);
        assert_eq!(
            parse_release_notes("**Name only**").summary,
            None,
            "a name alone leaves no summary"
        );
    }

    #[test]
    fn the_version_heading_and_empty_headings_are_left_out() {
        let notes =
            parse_release_notes("## [0.55.0] - 2026-12-08\nSummary.\n### Removed\n### Fixed\n- x");
        assert_eq!(notes.summary.as_deref(), Some("Summary."));
        assert_eq!(notes.sections.len(), 1);
        assert_eq!(notes.sections[0].heading.as_deref(), Some("Fixed"));
    }

    #[test]
    fn bullets_before_any_heading_have_none() {
        let notes = parse_release_notes("- one\n- two");
        assert_eq!(notes.summary, None);
        assert_eq!(notes.sections[0].heading, None);
        assert_eq!(notes.sections[0].items, vec!["one", "two"]);
    }

    #[test]
    fn empty_notes_are_empty() {
        assert!(parse_release_notes("").is_empty());
        assert!(parse_release_notes("\n   \n## [1.0.0]\n### Added\n-\n").is_empty());
    }

    #[test]
    fn garbage_becomes_plain_text_or_nothing() {
        let notes = parse_release_notes("[[[](((\u{202E}evil\u{0007} `` ** ]](x)\n");
        assert_eq!(notes.summary.as_deref(), Some("[[[]((( evil ]](x)"));
        assert_eq!(notes.sections, vec![]);
    }

    #[test]
    fn oversize_notes_leave_out_whole_items_and_never_cut_one() {
        let long_item = "word ".repeat(MAXIMUM_TEXT_CHARACTERS);
        let mut markdown = format!("{long_item}\n\n### Added\n- {long_item}\n");
        for index in 0..MAXIMUM_ITEMS + 10 {
            writeln!(markdown, "- item {index}").unwrap();
        }
        let notes = parse_release_notes(&markdown);
        assert_eq!(notes.summary, None);
        let items = &notes.sections[0].items;
        assert_eq!(items.len(), MAXIMUM_ITEMS);
        assert_eq!(items[0], "item 0");
        assert!(items.iter().all(|item| !item.ends_with('…')));
    }

    #[test]
    fn inline_markdown_keeps_only_the_words() {
        assert_eq!(
            plain_text("**Bold** `code` __under__ [link](https://a.b/c?d=(e)) end"),
            "Bold code under link end"
        );
        assert_eq!(plain_text("a [b] (c) [d](e)"), "a [b] (c) d");
    }
}
