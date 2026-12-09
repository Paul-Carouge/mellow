//! Purging a channel's recent messages, the `/clear` command (ADR-0068). Who may is decided by
//! `permissions::may_purge_messages` (ADR-0007); the messages go as `delete` takes one, by batches
//! on the single writer (ADR-0024), and the channel's audience gets one `MESSAGE_DELETE_BULK`.

use mellow_protocol::{
    AuditAction, GatewayEvent, MAXIMUM_PURGE_CONTAINS_LENGTH, MAXIMUM_PURGED_MESSAGES,
    MAXIMUM_TIMESTAMP_MILLISECONDS_SINCE_EPOCH, MELLOW_EPOCH_UNIX_MILLISECONDS, Permissions,
    PurgeMessagesRequest, PurgeMessagesResult, Snowflake,
};

use super::{MessageError, Messages, publish};
use crate::domain::guilds::GuildError;
use crate::domain::message_rules::MessageRuleViolation;
use crate::domain::permissions::may_purge_messages;
use crate::storage::messages::{self as storage, PurgeCandidate};

/// How far back a purge looks: its filters are checked on the channel's newest messages only, so
/// one that matches little never reads a whole history (about 50 ms of decrypted pages).
pub(crate) const PURGE_SCAN_WINDOW: u32 = 5_000;

/// What a purge keeps, read from its request.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PurgeFilter {
    limit: usize,
    /// The oldest id the time bound lets in; the epoch's first id without one.
    oldest_id: Snowflake,
    author_id: Option<Snowflake>,
    /// Lowercased, as the text it is looked for in.
    contains: Option<String>,
    has_link: bool,
    has_file: bool,
}

fn purge_filter_of(request: &PurgeMessagesRequest) -> Result<PurgeFilter, MessageError> {
    if request.limit == 0 || request.limit > MAXIMUM_PURGED_MESSAGES {
        return Err(MessageRuleViolation::Purge.into());
    }
    let contains = match request.contains.as_deref().map(str::trim) {
        None => None,
        Some(text) if text.is_empty() || text.chars().count() > MAXIMUM_PURGE_CONTAINS_LENGTH => {
            return Err(MessageRuleViolation::Purge.into());
        }
        Some(text) => Some(text.to_lowercase()),
    };
    let milliseconds_since_epoch = request
        .newer_than_unix_milliseconds
        .unwrap_or(0)
        .saturating_sub(MELLOW_EPOCH_UNIX_MILLISECONDS)
        .min(MAXIMUM_TIMESTAMP_MILLISECONDS_SINCE_EPOCH);
    Ok(PurgeFilter {
        limit: usize::try_from(request.limit).map_err(|_| MessageRuleViolation::Purge)?,
        oldest_id: Snowflake::from_parts(milliseconds_since_epoch, 0)?,
        author_id: request.author_id,
        contains,
        has_link: request.has_link,
        has_file: request.has_file,
    })
}

impl PurgeFilter {
    /// Every filter given must hold. A link is `http://` or `https://` anywhere, as search's
    /// `has:link`.
    fn keeps(&self, candidate: &PurgeCandidate) -> bool {
        if self
            .author_id
            .is_some_and(|author_id| author_id != candidate.author_id)
            || (self.has_file && !candidate.has_file)
        {
            return false;
        }
        if self.contains.is_none() && !self.has_link {
            return true;
        }
        let text = candidate.content.to_lowercase();
        self.contains
            .as_deref()
            .is_none_or(|contains| text.contains(contains))
            && (!self.has_link || text.contains("http://") || text.contains("https://"))
    }
}

impl Messages {
    /// Deletes the newest messages of the channel that pass the request's filters, or with
    /// `dry_run` only counts them. Audited with how many went (never what they said).
    pub(crate) async fn purge(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        request: &PurgeMessagesRequest,
    ) -> Result<PurgeMessagesResult, MessageError> {
        let filter = purge_filter_of(request)?;
        let (channel, permissions) = self
            .text_channel_and_permissions_requiring(user_id, channel_id, Permissions::VIEW_CHANNEL)
            .await?;
        // No one manages messages in a conversation, so a purge always has its guild.
        let guild_id = channel
            .guild_id()
            .filter(|_| may_purge_messages(permissions))
            .ok_or(GuildError::MissingPermissions)?;
        let ids = storage::find_purge_candidates(
            &self.database,
            channel.id(),
            filter.oldest_id,
            PURGE_SCAN_WINDOW,
            filter.limit,
            |candidate| filter.keeps(candidate),
        )
        .await?;
        if request.dry_run || ids.is_empty() {
            return Ok(PurgeMessagesResult {
                count: count_of(ids.len()),
            });
        }
        let audience = self.audience(&channel).await?;
        let audit = self.guilds.audit_entry(
            guild_id,
            user_id,
            AuditAction::MessageBulkDelete,
            filter.author_id,
            Some(channel.id()),
        )?;
        let purged = storage::purge_messages(&self.database, channel.id(), &ids, Some(audit)).await;
        if !purged.ids.is_empty() {
            publish(
                &self.guilds,
                &audience,
                &GatewayEvent::MessageDeleteBulk {
                    guild_id: Some(guild_id),
                    channel_id: channel.id(),
                    ids: purged.ids.clone(),
                },
            );
        }
        if let Some(error) = purged.interrupted_by {
            return Err(error.into());
        }
        Ok(PurgeMessagesResult {
            count: count_of(purged.ids.len()),
        })
    }
}

/// At most `MAXIMUM_PURGED_MESSAGES`, so it always fits.
fn count_of(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(MAXIMUM_PURGED_MESSAGES)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mellow_protocol::{
        AuditAction, AuditChangeKey, AuditLogQuery, CreateGuildRequest, CreateInviteRequest,
        Message, SendMessageRequest,
    };

    use super::*;
    use crate::domain::account_rules::{GuildCreationPolicy, RegistrationMode};
    use crate::domain::accounts::Accounts;
    use crate::domain::accounts::tests::{NOW, migrated_database, register_request};
    use crate::domain::guilds::Guilds;
    use crate::domain::snowflake_generator::SnowflakeGenerator;
    use crate::events::{EventHub, SharedEvent};
    use crate::storage::Database;

    const HOUR_MILLISECONDS: u64 = 3_600_000;

    struct Fixture {
        _directory: tempfile::TempDir,
        database: Database,
        messages: Messages,
        guilds: Arc<Guilds>,
        events: Arc<EventHub>,
        owner: Snowflake,
        member: Snowflake,
        guild_id: Snowflake,
        general: Snowflake,
    }

    async fn fixture() -> Fixture {
        let (directory, database) = migrated_database().await;
        let ids = Arc::new(SnowflakeGenerator::default());
        let accounts = Accounts::new(
            database.clone(),
            RegistrationMode::Open,
            ids.clone(),
            Arc::default(),
        );
        let mut users = Vec::new();
        for name in ["owner", "member"] {
            let session = accounts
                .register(register_request(name, &format!("{name}@example.org")), NOW)
                .await
                .unwrap();
            users.push(session.user.id);
        }
        let events = Arc::new(EventHub::default());
        let guilds = Arc::new(Guilds::new(
            database.clone(),
            ids.clone(),
            events.clone(),
            GuildCreationPolicy::Everyone,
        ));
        let guild = guilds
            .create_guild(
                users[0],
                false,
                CreateGuildRequest {
                    name: "Club".into(),
                    initial_categories: None,
                },
                NOW,
            )
            .await
            .unwrap();
        let invite = guilds
            .create_invite(users[0], guild.id, CreateInviteRequest::default(), NOW)
            .await
            .unwrap();
        guilds
            .join_with_invite(users[1], &invite.code, NOW)
            .await
            .unwrap();
        Fixture {
            _directory: directory,
            messages: Messages::new(database.clone(), ids, guilds.clone()),
            database,
            guilds,
            events,
            owner: users[0],
            member: users[1],
            guild_id: guild.id,
            general: guild.channels[1].id,
        }
    }

    impl Fixture {
        async fn send_at(&self, author: Snowflake, content: &str, at: u64) -> Message {
            self.messages
                .send(
                    author,
                    self.general,
                    SendMessageRequest {
                        content: content.into(),
                        reply_to_id: None,
                        nonce: None,
                        attachment_ids: Vec::new(),
                        forwarded_from: None,
                        poll: None,
                        checklist: None,
                        progress_bar: None,
                        role_menu: None,
                    },
                    at,
                )
                .await
                .unwrap()
        }

        async fn send(&self, author: Snowflake, content: &str) -> Message {
            self.send_at(author, content, NOW).await
        }

        async fn purge(
            &self,
            user: Snowflake,
            request: PurgeMessagesRequest,
        ) -> Result<u32, MessageError> {
            self.messages
                .purge(user, self.general, &request)
                .await
                .map(|result| result.count)
        }

        async fn remaining_ids(&self) -> Vec<Snowflake> {
            self.messages
                .list_messages(
                    self.owner,
                    self.general,
                    mellow_protocol::MessageHistoryQuery::default(),
                )
                .await
                .unwrap()
                .iter()
                .map(|message| message.id)
                .collect()
        }

        /// The owner's gateway queue, emptied of what came before.
        fn owner_events(&self) -> tokio::sync::mpsc::Receiver<SharedEvent> {
            let (session, mut events) = self
                .events
                .register_session(self.owner, [0; 32], 1)
                .unwrap();
            self.events.activate_session(session, &[self.guild_id]);
            while events.try_recv().is_ok() {}
            events
        }
    }

    fn limit(limit: u32) -> PurgeMessagesRequest {
        PurgeMessagesRequest {
            limit,
            ..PurgeMessagesRequest::default()
        }
    }

    fn candidate(author: u64, content: &str, has_file: bool) -> PurgeCandidate {
        PurgeCandidate {
            id: Snowflake::from_raw(1),
            author_id: Snowflake::from_raw(author),
            content: content.into(),
            has_file,
        }
    }

    #[test]
    fn the_limit_and_the_text_are_bounded_and_every_filter_must_hold() {
        for refused in [
            limit(0),
            limit(MAXIMUM_PURGED_MESSAGES + 1),
            PurgeMessagesRequest {
                contains: Some("   ".into()),
                ..limit(1)
            },
            PurgeMessagesRequest {
                contains: Some("a".repeat(MAXIMUM_PURGE_CONTAINS_LENGTH + 1)),
                ..limit(1)
            },
        ] {
            assert!(
                matches!(
                    purge_filter_of(&refused),
                    Err(MessageError::InvalidInput(MessageRuleViolation::Purge))
                ),
                "{refused:?}"
            );
        }
        let filter = purge_filter_of(&PurgeMessagesRequest {
            author_id: Some(Snowflake::from_raw(7)),
            contains: Some(" ÉTÉ ".into()),
            has_link: true,
            has_file: true,
            ..limit(MAXIMUM_PURGED_MESSAGES)
        })
        .unwrap();
        assert!(filter.keeps(&candidate(7, "Cet été : https://example.org", true)));
        assert!(!filter.keeps(&candidate(8, "Cet été : https://example.org", true)));
        assert!(!filter.keeps(&candidate(7, "Cet été : https://example.org", false)));
        assert!(!filter.keeps(&candidate(7, "Cet été : example.org", true)));
        assert!(!filter.keeps(&candidate(7, "Cet hiver : https://example.org", true)));
        assert!(
            purge_filter_of(&limit(1))
                .unwrap()
                .keeps(&candidate(9, "", false))
        );
    }

    #[test]
    fn a_time_bound_becomes_the_oldest_id_it_lets_in() {
        let at = MELLOW_EPOCH_UNIX_MILLISECONDS + 5_000;
        let filter = purge_filter_of(&PurgeMessagesRequest {
            newer_than_unix_milliseconds: Some(at),
            ..limit(1)
        })
        .unwrap();
        assert_eq!(filter.oldest_id, Snowflake::from_parts(5_000, 0).unwrap());
        let before_the_epoch = purge_filter_of(&PurgeMessagesRequest {
            newer_than_unix_milliseconds: Some(1),
            ..limit(1)
        })
        .unwrap();
        assert_eq!(before_the_epoch.oldest_id, Snowflake::from_raw(0));
        assert!(
            purge_filter_of(&PurgeMessagesRequest {
                newer_than_unix_milliseconds: Some(u64::MAX),
                ..limit(1)
            })
            .is_ok(),
            "a time past the last id matches nothing rather than failing"
        );
    }

    #[tokio::test]
    async fn members_without_manage_messages_cannot_purge_or_preview() {
        let fixture = fixture().await;
        let message = fixture.send(fixture.member, "mine").await;
        let refused = fixture.purge(fixture.member, limit(10)).await;
        let preview = fixture
            .purge(
                fixture.member,
                PurgeMessagesRequest {
                    dry_run: true,
                    ..limit(10)
                },
            )
            .await;
        let remaining = fixture.remaining_ids().await;
        fixture.database.close().await;
        for refused in [refused, preview] {
            assert!(
                matches!(
                    refused,
                    Err(MessageError::Guild(GuildError::MissingPermissions))
                ),
                "{refused:?}"
            );
        }
        assert_eq!(remaining, [message.id], "nothing was deleted");
    }

    #[tokio::test]
    async fn a_purge_deletes_the_newest_matches_with_one_event_and_one_audit_entry() {
        let fixture = fixture().await;
        let old = fixture
            .send_at(fixture.member, "spam old", NOW - 2 * HOUR_MILLISECONDS)
            .await;
        let kept = fixture.send(fixture.owner, "spam from the owner").await;
        let mut spam = Vec::new();
        for index in 0..4 {
            spam.push(fixture.send(fixture.member, &format!("SPAM {index}")).await);
        }
        let unrelated = fixture.send(fixture.member, "hello").await;
        let mut events = fixture.owner_events();
        let only_spam_of_the_last_hour = PurgeMessagesRequest {
            author_id: Some(fixture.member),
            contains: Some("spam".into()),
            newer_than_unix_milliseconds: Some(NOW - HOUR_MILLISECONDS),
            ..limit(3)
        };
        let preview = fixture
            .purge(
                fixture.owner,
                PurgeMessagesRequest {
                    dry_run: true,
                    ..only_spam_of_the_last_hour.clone()
                },
            )
            .await
            .unwrap();
        let after_preview = fixture.remaining_ids().await.len();
        let deleted = fixture
            .purge(fixture.owner, only_spam_of_the_last_hour)
            .await
            .unwrap();
        let remaining = fixture.remaining_ids().await;
        let entries = fixture
            .guilds
            .list_audit_log(fixture.owner, fixture.guild_id, AuditLogQuery::default())
            .await
            .unwrap();
        fixture.database.close().await;

        assert_eq!(
            (preview, after_preview),
            (3, 7),
            "a preview deletes nothing"
        );
        assert_eq!(deleted, 3);
        assert_eq!(
            remaining,
            [old.id, kept.id, spam[0].id, unrelated.id],
            "the three newest matches went; the older one was out of the time bound"
        );
        let payloads: Vec<serde_json::Value> = std::iter::from_fn(|| events.try_recv().ok())
            .map(|event| serde_json::from_str(&event.payload_json).unwrap())
            .collect();
        assert_eq!(payloads.len(), 1, "one event for the whole purge");
        assert_eq!(payloads[0]["t"], "MESSAGE_DELETE_BULK");
        assert_eq!(
            payloads[0]["data"]["ids"],
            serde_json::json!([
                spam[3].id.to_string(),
                spam[2].id.to_string(),
                spam[1].id.to_string()
            ])
        );
        let purges: Vec<_> = entries
            .iter()
            .filter(|entry| entry.action == AuditAction::MessageBulkDelete)
            .collect();
        assert_eq!(purges.len(), 1);
        assert_eq!(
            (
                purges[0].actor_id,
                purges[0].target_id,
                purges[0].context_id
            ),
            (
                Some(fixture.owner),
                Some(fixture.member),
                Some(fixture.general)
            )
        );
        assert_eq!(purges[0].changes.len(), 1);
        assert_eq!(
            (
                purges[0].changes[0].key,
                purges[0].changes[0].new_value.as_str()
            ),
            (AuditChangeKey::Count, "3")
        );
    }

    #[tokio::test]
    async fn a_batch_that_fails_leaves_the_event_and_the_audit_at_what_went() {
        let fixture = fixture().await;
        let mut sent = Vec::new();
        for index in 0..150 {
            sent.push(
                fixture
                    .send(fixture.member, &format!("filler {index}"))
                    .await,
            );
        }
        // The oldest is in the second batch of 100 (newest first): its deletion fails.
        let refused = sent[0].id.raw();
        // A trigger takes no bound parameter; the id is a number this test made.
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TRIGGER refuse_one BEFORE DELETE ON messages WHEN old.id = {refused}              BEGIN SELECT RAISE(ABORT, 'refused'); END"
        )))
        .execute(fixture.database.writer())
        .await
        .unwrap();
        let mut events = fixture.owner_events();
        let answer = fixture.purge(fixture.owner, limit(150)).await;
        let remaining = fixture.remaining_ids().await;
        let entries = fixture
            .guilds
            .list_audit_log(fixture.owner, fixture.guild_id, AuditLogQuery::default())
            .await
            .unwrap();
        fixture.database.close().await;

        assert!(answer.is_err(), "the request says it failed");
        let payloads: Vec<serde_json::Value> = std::iter::from_fn(|| events.try_recv().ok())
            .map(|event| serde_json::from_str(&event.payload_json).unwrap())
            .collect();
        assert_eq!(payloads.len(), 1, "one event for what went");
        assert_eq!(payloads[0]["t"], "MESSAGE_DELETE_BULK");
        assert_eq!(
            payloads[0]["data"]["ids"].as_array().map(Vec::len),
            Some(100)
        );
        let counts: Vec<&str> = entries
            .iter()
            .filter(|entry| entry.action == AuditAction::MessageBulkDelete)
            .map(|entry| entry.changes[0].new_value.as_str())
            .collect();
        assert_eq!(counts, ["100"], "the audit counts what went, nothing more");
        assert_eq!(remaining.len(), 50, "the failed batch rolled back whole");
    }

    #[tokio::test]
    async fn links_files_and_the_cap_narrow_what_goes_and_batches_count_into_one_entry() {
        let fixture = fixture().await;
        let with_link = fixture
            .send(fixture.member, "see HTTPS://example.org")
            .await;
        let with_file = fixture.send(fixture.member, "a file").await;
        sqlx::query(
            "INSERT INTO attachments (id, channel_id, uploader_id, message_id, file_name, \
             content_type, size_bytes, created_at_unix_milliseconds) \
             VALUES (?, ?, ?, ?, 'notes.txt', 'text/plain', 1, 0)",
        )
        .bind(i64::try_from(with_file.id.raw()).unwrap() + 1)
        .bind(i64::try_from(fixture.general.raw()).unwrap())
        .bind(i64::try_from(fixture.member.raw()).unwrap())
        .bind(i64::try_from(with_file.id.raw()).unwrap())
        .execute(fixture.database.writer())
        .await
        .unwrap();
        for index in 0..250 {
            fixture
                .send(fixture.member, &format!("filler {index}"))
                .await;
        }
        let links = fixture
            .purge(
                fixture.owner,
                PurgeMessagesRequest {
                    has_link: true,
                    dry_run: true,
                    ..limit(MAXIMUM_PURGED_MESSAGES)
                },
            )
            .await
            .unwrap();
        let files = fixture
            .purge(
                fixture.owner,
                PurgeMessagesRequest {
                    has_file: true,
                    ..limit(MAXIMUM_PURGED_MESSAGES)
                },
            )
            .await
            .unwrap();
        let attachment_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attachments")
            .fetch_one(fixture.database.readers())
            .await
            .unwrap();
        let everything = fixture
            .purge(fixture.owner, limit(MAXIMUM_PURGED_MESSAGES))
            .await
            .unwrap();
        let entries = fixture
            .guilds
            .list_audit_log(fixture.owner, fixture.guild_id, AuditLogQuery::default())
            .await
            .unwrap();
        let remaining = fixture.remaining_ids().await;
        fixture.database.close().await;

        assert_eq!((links, files), (1, 1));
        assert_eq!(attachment_rows, 0, "the file's row went with its message");
        assert_eq!(everything, 251, "three batches");
        assert!(remaining.is_empty(), "{with_link:?} went too");
        let counts: Vec<&str> = entries
            .iter()
            .filter(|entry| entry.action == AuditAction::MessageBulkDelete)
            .map(|entry| entry.changes[0].new_value.as_str())
            .collect();
        assert_eq!(counts, ["251", "1"], "newest first, one entry per purge");
    }

    #[tokio::test]
    async fn a_purge_reads_the_channels_newest_messages_through_its_index() {
        let fixture = fixture().await;
        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "EXPLAIN QUERY PLAN {}",
            storage::PURGE_CANDIDATES_QUERY
        )))
        .bind(1_i64)
        .bind(0_i64)
        .bind(5_000_i64)
        .fetch_all(fixture.database.readers())
        .await
        .unwrap();
        let plan: Vec<String> = plan.into_iter().map(|row| row.3).collect();
        fixture.database.close().await;
        assert!(
            plan.iter().all(|step| !step.starts_with("SCAN messages")),
            "{plan:?}"
        );
        assert!(
            !plan.iter().any(|step| step.contains("TEMP B-TREE")),
            "{plan:?}"
        );
    }
}
