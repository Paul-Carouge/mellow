//! The "/clear" dialog's rules (the web's `purge-form.ts`, ADR-0068): what the instance would
//! refuse, said before asking, the author typed by name, and the request a draft becomes, for the
//! preview and for the purge itself.

use mellow_protocol::{
    MAXIMUM_PURGE_CONTAINS_LENGTH, MAXIMUM_PURGED_MESSAGES, PublicUser, PurgeMessagesRequest,
    Snowflake,
};

use super::poll_form::character_count;
use super::search_text::fold_for_search;
use super::unicode_classes::js_trim;

/// How many a new purge deletes: a screenful of spam, well under the cap.
pub const DEFAULT_PURGE_COUNT: u32 = 50;
/// "Sent": any time, the last hour, day or week. 0 is any time.
pub const PURGE_PERIODS_IN_HOURS: [u32; 4] = [0, 1, 24, 168];
const HOUR_MILLISECONDS: u64 = 3_600_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgeDraft {
    /// As typed: a whole number from 1 to `MAXIMUM_PURGED_MESSAGES`.
    pub count: String,
    /// A member's name as typed, with or without "@"; empty for anyone.
    pub author: String,
    pub contains: String,
    pub has_link: bool,
    pub has_file: bool,
    /// One of `PURGE_PERIODS_IN_HOURS`.
    pub period_hours: u32,
}

impl Default for PurgeDraft {
    fn default() -> Self {
        Self {
            count: DEFAULT_PURGE_COUNT.to_string(),
            author: String::new(),
            contains: String::new(),
            has_link: false,
            has_file: false,
            period_hours: 0,
        }
    }
}

/// Who the typed name is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PurgeAuthor {
    /// Nothing typed: anyone's messages.
    Anyone,
    Found(Snowflake),
    /// No one known here goes by that name, or several share it as a display name.
    Unknown,
}

/// The person `typed` names among `people` (the server's members and the channel's authors):
/// their unique name first (ADR-0048), else a display name only one of them has; case and
/// accents ignored, a leading "@" too.
#[must_use]
pub fn purge_author_of<'person>(
    typed: &str,
    people: impl IntoIterator<Item = &'person PublicUser>,
) -> PurgeAuthor {
    let typed = js_trim(typed);
    let folded = fold_for_search(js_trim(typed.strip_prefix('@').unwrap_or(typed)));
    if folded.is_empty() {
        return PurgeAuthor::Anyone;
    }
    let mut by_display_name = None;
    let mut display_name_matches = 0_usize;
    for person in people {
        if fold_for_search(&person.username) == folded {
            return PurgeAuthor::Found(person.id);
        }
        if fold_for_search(&person.display_name) == folded && by_display_name != Some(person.id) {
            by_display_name = Some(person.id);
            display_name_matches += 1;
        }
    }
    match (by_display_name, display_name_matches) {
        (Some(id), 1) => PurgeAuthor::Found(id),
        _ => PurgeAuthor::Unknown,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PurgeDraftProblems {
    pub is_count_invalid: bool,
    pub is_author_unknown: bool,
    pub is_contains_too_long: bool,
}

impl PurgeDraftProblems {
    #[must_use]
    pub fn has_any(self) -> bool {
        self.is_count_invalid || self.is_author_unknown || self.is_contains_too_long
    }
}

fn count_of(draft: &PurgeDraft) -> Option<u32> {
    js_trim(&draft.count)
        .parse::<u32>()
        .ok()
        .filter(|count| (1..=MAXIMUM_PURGED_MESSAGES).contains(count))
}

#[must_use]
pub fn purge_draft_problems(draft: &PurgeDraft, author: PurgeAuthor) -> PurgeDraftProblems {
    PurgeDraftProblems {
        is_count_invalid: count_of(draft).is_none(),
        is_author_unknown: author == PurgeAuthor::Unknown,
        is_contains_too_long: character_count(&draft.contains) > MAXIMUM_PURGE_CONTAINS_LENGTH,
    }
}

/// What is asked, once the draft has no problem: `dry_run` for the preview. The period counts
/// back from `now_unix_milliseconds`.
#[must_use]
pub fn purge_request_of(
    draft: &PurgeDraft,
    author: PurgeAuthor,
    now_unix_milliseconds: u64,
    dry_run: bool,
) -> Option<PurgeMessagesRequest> {
    if purge_draft_problems(draft, author).has_any() {
        return None;
    }
    let contains = js_trim(&draft.contains);
    Some(PurgeMessagesRequest {
        limit: count_of(draft)?,
        author_id: match author {
            PurgeAuthor::Found(id) => Some(id),
            PurgeAuthor::Anyone | PurgeAuthor::Unknown => None,
        },
        contains: (!contains.is_empty()).then(|| contains.to_owned()),
        has_link: draft.has_link,
        has_file: draft.has_file,
        newer_than_unix_milliseconds: (draft.period_hours > 0).then(|| {
            now_unix_milliseconds.saturating_sub(u64::from(draft.period_hours) * HOUR_MILLISECONDS)
        }),
        dry_run,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: u64, username: &str, display_name: &str) -> PublicUser {
        PublicUser {
            id: Snowflake::from_raw(id),
            username: username.into(),
            display_name: display_name.into(),
            avatar: None,
            banner: None,
        }
    }

    #[test]
    fn the_author_is_found_by_unique_name_then_by_a_display_name_only_one_has() {
        let people = [
            person(1, "ana", "Ana"),
            person(2, "bob", "Léa"),
            person(3, "chloe", "Léa"),
            person(4, "léa", "Dan"),
        ];
        assert_eq!(purge_author_of("  ", &people), PurgeAuthor::Anyone);
        assert_eq!(
            purge_author_of("@ANA", &people),
            PurgeAuthor::Found(Snowflake::from_raw(1))
        );
        assert_eq!(
            purge_author_of("Lea", &people),
            PurgeAuthor::Found(Snowflake::from_raw(4)),
            "a unique name wins over two display names"
        );
        assert_eq!(
            purge_author_of("dan", &people),
            PurgeAuthor::Found(Snowflake::from_raw(4))
        );
        assert_eq!(purge_author_of("eve", &people), PurgeAuthor::Unknown);
        let twins = [person(2, "bob", "Léa"), person(3, "chloe", "Léa")];
        assert_eq!(purge_author_of("léa", &twins), PurgeAuthor::Unknown);
        let listed_twice = [person(2, "bob", "Léa"), person(2, "bob", "Léa")];
        assert_eq!(
            purge_author_of("léa", &listed_twice),
            PurgeAuthor::Found(Snowflake::from_raw(2)),
            "a member who also wrote in the channel is one person"
        );
    }

    #[test]
    fn a_draft_becomes_its_request_once_nothing_is_wrong() {
        let draft = PurgeDraft {
            count: " 20 ".into(),
            contains: "  spam ".into(),
            has_link: true,
            period_hours: 24,
            ..PurgeDraft::default()
        };
        let author = PurgeAuthor::Found(Snowflake::from_raw(9));
        assert_eq!(
            purge_request_of(&draft, author, 100 * HOUR_MILLISECONDS, true),
            Some(PurgeMessagesRequest {
                limit: 20,
                author_id: Some(Snowflake::from_raw(9)),
                contains: Some("spam".into()),
                has_link: true,
                has_file: false,
                newer_than_unix_milliseconds: Some(76 * HOUR_MILLISECONDS),
                dry_run: true,
            })
        );
        let plain =
            purge_request_of(&PurgeDraft::default(), PurgeAuthor::Anyone, 0, false).unwrap();
        assert_eq!(
            (
                plain.limit,
                plain.contains,
                plain.newer_than_unix_milliseconds
            ),
            (DEFAULT_PURGE_COUNT, None, None)
        );
        for count in ["0", "501", "ten", "2.5", ""] {
            let draft = PurgeDraft {
                count: count.into(),
                ..PurgeDraft::default()
            };
            assert!(
                purge_draft_problems(&draft, PurgeAuthor::Anyone).is_count_invalid,
                "{count}"
            );
            assert_eq!(
                purge_request_of(&draft, PurgeAuthor::Anyone, 0, false),
                None
            );
        }
        let too_long = PurgeDraft {
            contains: "a".repeat(MAXIMUM_PURGE_CONTAINS_LENGTH + 1),
            ..PurgeDraft::default()
        };
        assert!(purge_draft_problems(&too_long, PurgeAuthor::Anyone).is_contains_too_long);
        assert!(
            purge_draft_problems(&PurgeDraft::default(), PurgeAuthor::Unknown).is_author_unknown
        );
    }
}
