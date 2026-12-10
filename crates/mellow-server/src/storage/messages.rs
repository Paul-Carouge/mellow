//! Messages, pins, mentions and read states (migrations 0003, 0012, 0016 and 0035).

use futures_util::TryStreamExt as _;
use mellow_protocol::{AuditChange, AuditChangeKey, ForwardOrigin, Snowflake};

use super::Database;

use crate::storage::audit_log::{NewAuditEntry, insert_audit_entry, update_audit_entry_changes};
use crate::storage::guilds::GuildStorageError;
use crate::storage::link_previews::{StoredLinkPreview, keep_previews_of_links};
use crate::storage::sqlite_integers::{
    IntegerOutOfRange, convert_integer, lookup_integer, to_snowflake, to_sqlite_integer,
};

#[derive(Debug, thiserror::Error)]
pub(crate) enum MessageStorageError {
    #[error(transparent)]
    IntegerOutOfRange(#[from] IntegerOutOfRange),
    #[error("database error")]
    Database(#[from] sqlx::Error),
    #[error("cannot record the audit entry")]
    AuditEntry(#[from] GuildStorageError),
    #[error("a stored mention list is not a JSON array of ids")]
    InvalidMentionList,
    #[error("a link embed cannot be written as JSON")]
    UnwritableLinkEmbed,
    /// An attachment id that is not an unsent upload of this author to this channel.
    #[error("attachment unavailable")]
    AttachmentUnavailable,
    /// The message being forwarded, or one of its files, was deleted since it was read.
    #[error("forwarded message gone")]
    ForwardedMessageGone,
    /// A role a role menu names was deleted, or belongs to another guild (ADR-0069).
    #[error("role menu role gone")]
    RoleMenuRoleGone,
}

/// Which optional parts some of the messages carry. Most history pages carry none, and each part
/// costs a read of its own (`docs/performance/2026-12/server.md` §3.2).
// One answer per optional part, as the statement reads them: not a state machine.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct MessageExtrasPresent {
    pub(crate) has_polls: bool,
    /// Checklists, progress bars or role menus.
    pub(crate) has_trackers: bool,
    pub(crate) has_calls: bool,
    pub(crate) has_link_previews: bool,
}

/// Which optional parts `message_ids` carry, in one statement (every table is keyed by its
/// message, so each check is an index search).
pub(crate) async fn extras_present_in(
    database: &Database,
    message_ids: &[Snowflake],
) -> Result<MessageExtrasPresent, MessageStorageError> {
    if message_ids.is_empty() {
        return Ok(MessageExtrasPresent::default());
    }
    let (has_polls, has_trackers, has_calls, has_link_previews): (bool, bool, bool, bool) =
        sqlx::query_as(
            "WITH ids(id) AS (SELECT value FROM json_each(?)) \
             SELECT \
             EXISTS (SELECT 1 FROM polls WHERE message_id IN (SELECT id FROM ids)), \
             EXISTS (SELECT 1 FROM checklists WHERE message_id IN (SELECT id FROM ids)) \
             OR EXISTS (SELECT 1 FROM progress_bars WHERE message_id IN (SELECT id FROM ids)) \
             OR EXISTS (SELECT 1 FROM role_menus WHERE message_id IN (SELECT id FROM ids)), \
             EXISTS (SELECT 1 FROM call_messages WHERE message_id IN (SELECT id FROM ids)), \
             EXISTS (SELECT 1 FROM message_link_previews WHERE message_id IN (SELECT id FROM ids))",
        )
        .bind(json_array_of_ids(message_ids))
        .fetch_one(database.readers())
        .await?;
    Ok(MessageExtrasPresent {
        has_polls,
        has_trackers,
        has_calls,
        has_link_previews,
    })
}

/// The ids as a JSON array: one bound value, read by SQLite's `json_each`. An id SQLite cannot
/// hold becomes a number no INTEGER column equals, so it matches nothing.
pub(crate) fn json_array_of_ids(ids: &[Snowflake]) -> String {
    let ids: Vec<String> = ids.iter().map(|id| id.raw().to_string()).collect();
    format!("[{}]", ids.join(","))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredMessage {
    pub(crate) id: Snowflake,
    pub(crate) channel_id: Snowflake,
    pub(crate) author_id: Snowflake,
    pub(crate) author_username: String,
    pub(crate) author_display_name: String,
    pub(crate) content: String,
    pub(crate) reply_to_id: Option<Snowflake>,
    pub(crate) edited_at_unix_milliseconds: Option<u64>,
    pub(crate) is_pinned: bool,
    /// By id, so REST answers and events list them alike.
    pub(crate) mention_ids: Vec<Snowflake>,
    /// By id too (ADR-0040).
    pub(crate) mention_role_ids: Vec<Snowflake>,
    pub(crate) forwarded_from: Option<ForwardOrigin>,
}

/// Who a message mentions, decided by the domain (`domain::mentions`) and stored with it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MessageMentions {
    pub(crate) user_ids: Vec<Snowflake>,
    /// Roles, and the guild's id for `@everyone` (ADR-0040).
    pub(crate) role_ids: Vec<Snowflake>,
}

type MessageRow = (
    i64,
    i64,
    i64,
    String,
    String,
    String,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    String,
    String,
    Option<i64>,
    Option<i64>,
);

/// A macro so queries stay `&'static str` through `concat!` (sqlx refuses runtime-built SQL).
macro_rules! select_message_columns {
    () => {
        "SELECT messages.id, messages.channel_id, messages.author_id, users.username, \
         users.display_name, messages.content, messages.reply_to_id, \
         messages.edited_at_unix_milliseconds, messages.pinned_at_unix_milliseconds, \
         (SELECT json_group_array(message_mentions.user_id) FROM message_mentions \
         WHERE message_mentions.message_id = messages.id), \
         (SELECT json_group_array(message_role_mentions.role_id) FROM message_role_mentions \
         WHERE message_role_mentions.message_id = messages.id), \
         messages.forwarded_from_channel_id, messages.forwarded_from_message_id \
         FROM messages JOIN users ON users.id = messages.author_id "
    };
}

/// The same columns, for `UPDATE … RETURNING` and `INSERT … RETURNING` on `messages`.
macro_rules! returning_message_columns {
    () => {
        "RETURNING id, channel_id, author_id, \
         (SELECT username FROM users WHERE users.id = author_id), \
         (SELECT display_name FROM users WHERE users.id = author_id), \
         content, reply_to_id, edited_at_unix_milliseconds, pinned_at_unix_milliseconds, \
         (SELECT json_group_array(message_mentions.user_id) FROM message_mentions \
         WHERE message_mentions.message_id = messages.id), \
         (SELECT json_group_array(message_role_mentions.role_id) FROM message_role_mentions \
         WHERE message_role_mentions.message_id = messages.id), \
         forwarded_from_channel_id, forwarded_from_message_id"
    };
}

fn sorted_ids(mut ids: Vec<Snowflake>) -> Vec<Snowflake> {
    ids.sort_unstable_by_key(|id| id.raw());
    ids
}

fn ids_from_json_array(json: &str) -> Result<Vec<Snowflake>, MessageStorageError> {
    Ok(sorted_ids(
        serde_json::from_str::<Vec<i64>>(json)
            .map_err(|_| MessageStorageError::InvalidMentionList)?
            .into_iter()
            .map(to_snowflake)
            .collect::<Result<_, _>>()?,
    ))
}

fn message_from_row(row: MessageRow) -> Result<StoredMessage, MessageStorageError> {
    let (
        id,
        channel_id,
        author_id,
        username,
        display_name,
        content,
        reply_to_id,
        edited_at,
        pinned_at,
        mention_ids_json,
        mention_role_ids_json,
        forwarded_from_channel_id,
        forwarded_from_message_id,
    ) = row;
    Ok(StoredMessage {
        id: to_snowflake(id)?,
        channel_id: to_snowflake(channel_id)?,
        author_id: to_snowflake(author_id)?,
        author_username: username,
        author_display_name: display_name,
        content,
        reply_to_id: reply_to_id.map(to_snowflake).transpose()?,
        edited_at_unix_milliseconds: edited_at.map(convert_integer::<_, u64>).transpose()?,
        is_pinned: pinned_at.is_some(),
        mention_ids: ids_from_json_array(&mention_ids_json)?,
        mention_role_ids: ids_from_json_array(&mention_role_ids_json)?,
        forwarded_from: match (forwarded_from_channel_id, forwarded_from_message_id) {
            (Some(channel_id), Some(message_id)) => Some(ForwardOrigin {
                channel_id: to_snowflake(channel_id)?,
                message_id: to_snowflake(message_id)?,
            }),
            _ => None,
        },
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewMessage {
    pub(crate) id: Snowflake,
    pub(crate) channel_id: Snowflake,
    pub(crate) author_id: Snowflake,
    pub(crate) content: String,
    pub(crate) reply_to_id: Option<Snowflake>,
    /// Kept so a retry with the same nonce finds this message; never returned in history.
    pub(crate) nonce: Option<String>,
    /// Unsent uploads of the author to this channel, linked in the same transaction.
    pub(crate) attachment_ids: Vec<Snowflake>,
    /// Stored in the same transaction (`domain::mentions`).
    pub(crate) mentions: MessageMentions,
    /// A forward (ADR-0039): its origin, and its attachments as copies of the original's.
    pub(crate) forward: Option<NewForward>,
    /// A poll (ADR-0043), stored in the same transaction.
    pub(crate) poll: Option<crate::storage::polls::NewStoredPoll>,
    /// A checklist or a progress bar (ADR-0047), stored in the same transaction.
    pub(crate) tracker: Option<crate::storage::checklists::NewTracker>,
    /// A call's message (ADR-0062): its record is stored in the same transaction.
    pub(crate) is_call: bool,
}

/// What a forward copies, decided by the domain before the write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewForward {
    pub(crate) origin: ForwardOrigin,
    /// The message whose attachments are copied: the one forwarded, which may itself be a forward.
    pub(crate) copied_message_id: Snowflake,
    pub(crate) copied_attachments: Vec<CopiedAttachment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CopiedAttachment {
    pub(crate) new_id: Snowflake,
    pub(crate) original_id: Snowflake,
}

async fn insert_mentions(
    connection: &mut sqlx::SqliteConnection,
    channel_id: Snowflake,
    message_id: Snowflake,
    mentions: &MessageMentions,
) -> Result<(), MessageStorageError> {
    for role_id in &mentions.role_ids {
        sqlx::query(
            "INSERT OR IGNORE INTO message_role_mentions (role_id, channel_id, message_id) \
             VALUES (?, ?, ?)",
        )
        .bind(to_sqlite_integer(role_id.raw())?)
        .bind(to_sqlite_integer(channel_id.raw())?)
        .bind(to_sqlite_integer(message_id.raw())?)
        .execute(&mut *connection)
        .await?;
    }
    for user_id in &mentions.user_ids {
        sqlx::query(
            "INSERT OR IGNORE INTO message_mentions (user_id, channel_id, message_id) \
             VALUES (?, ?, ?)",
        )
        .bind(to_sqlite_integer(user_id.raw())?)
        .bind(to_sqlite_integer(channel_id.raw())?)
        .bind(to_sqlite_integer(message_id.raw())?)
        .execute(&mut *connection)
        .await?;
    }
    Ok(())
}

/// Inserts the message and returns it with its author's public fields.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn insert_message(
    database: &Database,
    message: &NewMessage,
) -> Result<StoredMessage, MessageStorageError> {
    let mut transaction = database.writer().begin().await?;
    let row: MessageRow = sqlx::query_as(concat!(
        "INSERT INTO messages (id, channel_id, author_id, content, reply_to_id, nonce, \
         forwarded_from_channel_id, forwarded_from_message_id) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?) ",
        returning_message_columns!()
    ))
    .bind(to_sqlite_integer(message.id.raw())?)
    .bind(to_sqlite_integer(message.channel_id.raw())?)
    .bind(to_sqlite_integer(message.author_id.raw())?)
    .bind(&message.content)
    .bind(
        message
            .reply_to_id
            .map(|id| to_sqlite_integer(id.raw()))
            .transpose()?,
    )
    .bind(&message.nonce)
    .bind(
        message
            .forward
            .as_ref()
            .map(|forward| to_sqlite_integer(forward.origin.channel_id.raw()))
            .transpose()?,
    )
    .bind(
        message
            .forward
            .as_ref()
            .map(|forward| to_sqlite_integer(forward.origin.message_id.raw()))
            .transpose()?,
    )
    .fetch_one(&mut *transaction)
    .await?;
    for attachment_id in &message.attachment_ids {
        let linked = sqlx::query(
            "UPDATE attachments SET message_id = ? \
             WHERE id = ? AND uploader_id = ? AND channel_id = ? AND message_id IS NULL",
        )
        .bind(to_sqlite_integer(message.id.raw())?)
        .bind(lookup_integer(*attachment_id).ok_or(MessageStorageError::AttachmentUnavailable)?)
        .bind(to_sqlite_integer(message.author_id.raw())?)
        .bind(to_sqlite_integer(message.channel_id.raw())?)
        .execute(&mut *transaction)
        .await?
        .rows_affected();
        if linked != 1 {
            // Dropping the transaction rolls the message back too.
            return Err(MessageStorageError::AttachmentUnavailable);
        }
    }
    if let Some(forward) = &message.forward {
        copy_attachments(&mut transaction, message, forward).await?;
    }
    if let Some(poll) = &message.poll {
        crate::storage::polls::insert_poll(&mut transaction, message.id, poll).await?;
    }
    if let Some(tracker) = &message.tracker {
        crate::storage::checklists::insert_tracker(&mut transaction, message.id, tracker).await?;
    }
    if message.is_call {
        crate::storage::call_messages::insert_call_record(&mut transaction, message.id).await?;
    }
    insert_mentions(
        &mut transaction,
        message.channel_id,
        message.id,
        &message.mentions,
    )
    .await?;
    transaction.commit().await?;
    // RETURNING ran before the mentions were stored.
    Ok(StoredMessage {
        mention_ids: sorted_ids(message.mentions.user_ids.clone()),
        mention_role_ids: sorted_ids(message.mentions.role_ids.clone()),
        ..message_from_row(row)?
    })
}

/// New rows on the original attachments' sealed files and previews (ADR-0039), marked as copies:
/// no quota, never queued for compression themselves (the original's compression moves them).
/// An original message or attachment gone meanwhile fails the whole send, files or not.
async fn copy_attachments(
    connection: &mut sqlx::SqliteConnection,
    message: &NewMessage,
    forward: &NewForward,
) -> Result<(), MessageStorageError> {
    let original_exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM messages WHERE id = ?)")
            .bind(to_sqlite_integer(forward.copied_message_id.raw())?)
            .fetch_one(&mut *connection)
            .await?;
    if !original_exists {
        return Err(MessageStorageError::ForwardedMessageGone);
    }
    for CopiedAttachment {
        new_id,
        original_id,
    } in &forward.copied_attachments
    {
        let copied = sqlx::query(
            "INSERT INTO attachments (id, channel_id, uploader_id, message_id, file_name, \
             content_type, size_bytes, width, height, created_at_unix_milliseconds, file_id, \
             preview_file_id, preview_content_type, preview_size_bytes, \
             optimization_attempted_at_unix_milliseconds, compression_version, is_forwarded_copy) \
             SELECT ?, ?, ?, ?, file_name, content_type, size_bytes, width, height, \
             created_at_unix_milliseconds, COALESCE(file_id, id), preview_file_id, \
             preview_content_type, preview_size_bytes, created_at_unix_milliseconds, 1, 1 \
             FROM attachments WHERE id = ? AND message_id = ?",
        )
        .bind(to_sqlite_integer(new_id.raw())?)
        .bind(to_sqlite_integer(message.channel_id.raw())?)
        .bind(to_sqlite_integer(message.author_id.raw())?)
        .bind(to_sqlite_integer(message.id.raw())?)
        .bind(to_sqlite_integer(original_id.raw())?)
        .bind(to_sqlite_integer(forward.copied_message_id.raw())?)
        .execute(&mut *connection)
        .await?
        .rows_affected();
        if copied != 1 {
            return Err(MessageStorageError::ForwardedMessageGone);
        }
    }
    Ok(())
}

/// The message if it exists in `channel_id`; a message of another channel is not found.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn find_message_in_channel(
    database: &Database,
    channel_id: Snowflake,
    message_id: Snowflake,
) -> Result<Option<StoredMessage>, MessageStorageError> {
    let (Some(channel_id), Some(message_id)) =
        (lookup_integer(channel_id), lookup_integer(message_id))
    else {
        return Ok(None);
    };
    let row: Option<MessageRow> = sqlx::query_as(concat!(
        select_message_columns!(),
        "WHERE messages.channel_id = ? AND messages.id = ?"
    ))
    .bind(channel_id)
    .bind(message_id)
    .fetch_optional(database.readers())
    .await?;
    row.map(message_from_row).transpose()
}

/// The messages of `message_ids` that still exist, in no particular order.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn find_messages_by_ids(
    database: &Database,
    message_ids: &[Snowflake],
) -> Result<Vec<StoredMessage>, MessageStorageError> {
    let rows: Vec<MessageRow> = sqlx::query_as(concat!(
        select_message_columns!(),
        "WHERE messages.id IN (SELECT value FROM json_each(?))"
    ))
    .bind(json_array_of_ids(message_ids))
    .fetch_all(database.readers())
    .await?;
    rows.into_iter().map(message_from_row).collect()
}

/// The message `author_id` already sent to `channel_id` with this nonce, if any.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn find_message_by_nonce(
    database: &Database,
    channel_id: Snowflake,
    author_id: Snowflake,
    nonce: &str,
) -> Result<Option<StoredMessage>, MessageStorageError> {
    let row: Option<MessageRow> = sqlx::query_as(concat!(
        select_message_columns!(),
        "WHERE messages.channel_id = ? AND messages.author_id = ? AND messages.nonce = ?"
    ))
    .bind(to_sqlite_integer(channel_id.raw())?)
    .bind(to_sqlite_integer(author_id.raw())?)
    .bind(nonce)
    .fetch_optional(database.readers())
    .await?;
    row.map(message_from_row).transpose()
}

/// Which page of history to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryPage {
    Newest,
    Before(Snowflake),
    After(Snowflake),
}

/// Up to `limit` messages of the page, in chronological order (oldest first).
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn list_messages(
    database: &Database,
    channel_id: Snowflake,
    page: HistoryPage,
    limit: u32,
) -> Result<Vec<StoredMessage>, MessageStorageError> {
    let channel_id = to_sqlite_integer(channel_id.raw())?;
    let limit = i64::from(limit);
    // A cursor beyond SQLite's range is past every stored id.
    let saturated_cursor = |cursor: Snowflake| i64::try_from(cursor.raw()).unwrap_or(i64::MAX);
    let rows: Vec<MessageRow> = match page {
        HistoryPage::Newest => {
            sqlx::query_as(concat!(
                "SELECT * FROM (",
                select_message_columns!(),
                "WHERE messages.channel_id = ? ORDER BY messages.id DESC LIMIT ?",
                ") ORDER BY 1"
            ))
            .bind(channel_id)
            .bind(limit)
            .fetch_all(database.readers())
            .await?
        }
        HistoryPage::Before(cursor) => sqlx::query_as(concat!(
            "SELECT * FROM (",
            select_message_columns!(),
            "WHERE messages.channel_id = ? AND messages.id < ? ORDER BY messages.id DESC LIMIT ?",
            ") ORDER BY 1"
        ))
        .bind(channel_id)
        .bind(saturated_cursor(cursor))
        .bind(limit)
        .fetch_all(database.readers())
        .await?,
        HistoryPage::After(cursor) => {
            sqlx::query_as(concat!(
                select_message_columns!(),
                "WHERE messages.channel_id = ? AND messages.id > ? ORDER BY messages.id LIMIT ?"
            ))
            .bind(channel_id)
            .bind(saturated_cursor(cursor))
            .bind(limit)
            .fetch_all(database.readers())
            .await?
        }
    };
    rows.into_iter().map(message_from_row).collect()
}

/// Replaces the content, stamps the edit time and drops the previews of links not in
/// `kept_links` (ADR-0041); returns the updated message with the previews it kept, or `None` if
/// it was deleted meanwhile.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn update_message_content(
    database: &Database,
    channel_id: Snowflake,
    message_id: Snowflake,
    content: &str,
    mentions: &MessageMentions,
    kept_links: &[&str],
    edited_at_unix_milliseconds: u64,
) -> Result<Option<(StoredMessage, Vec<StoredLinkPreview>)>, MessageStorageError> {
    let mut transaction = database.writer().begin_with("BEGIN IMMEDIATE").await?;
    let row: Option<MessageRow> = sqlx::query_as(concat!(
        "UPDATE messages SET content = ?, edited_at_unix_milliseconds = ? \
         WHERE id = ? AND channel_id = ? ",
        returning_message_columns!()
    ))
    .bind(content)
    .bind(to_sqlite_integer(edited_at_unix_milliseconds)?)
    .bind(to_sqlite_integer(message_id.raw())?)
    .bind(to_sqlite_integer(channel_id.raw())?)
    .fetch_optional(&mut *transaction)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    for table_query in [
        "DELETE FROM message_mentions WHERE message_id = ?",
        "DELETE FROM message_role_mentions WHERE message_id = ?",
    ] {
        sqlx::query(table_query)
            .bind(to_sqlite_integer(message_id.raw())?)
            .execute(&mut *transaction)
            .await?;
    }
    insert_mentions(&mut transaction, channel_id, message_id, mentions).await?;
    let kept_previews = keep_previews_of_links(&mut transaction, message_id, kept_links).await?;
    transaction.commit().await?;
    // RETURNING ran before the mentions were replaced.
    Ok(Some((
        StoredMessage {
            mention_ids: sorted_ids(mentions.user_ids.clone()),
            mention_role_ids: sorted_ids(mentions.role_ids.clone()),
            ..message_from_row(row)?
        },
        kept_previews,
    )))
}

/// `audit` records a moderator deleting someone else's message, in the same transaction; an
/// author deleting their own message records nothing.
///
/// # Errors
/// Fails on database errors. Nothing is written then.
pub(crate) async fn delete_message(
    database: &Database,
    message_id: Snowflake,
    audit: Option<&NewAuditEntry>,
) -> Result<(), MessageStorageError> {
    let mut transaction = database.writer().begin_with("BEGIN IMMEDIATE").await?;
    let deleted = sqlx::query("DELETE FROM messages WHERE id = ?")
        .bind(to_sqlite_integer(message_id.raw())?)
        .execute(&mut *transaction)
        .await?
        .rows_affected();
    if deleted > 0
        && let Some(audit) = audit
    {
        insert_audit_entry(&mut transaction, audit).await?;
    }
    transaction.commit().await?;
    Ok(())
}

/// A message a purge looks at, as its filter reads it (ADR-0068).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PurgeCandidate {
    pub(crate) id: Snowflake,
    pub(crate) author_id: Snowflake,
    pub(crate) content: String,
    pub(crate) has_file: bool,
}

/// A channel's newest messages from an id on, with whether each has a file: walks the
/// `(channel_id, id)` index backwards (a test reads its plan).
pub(crate) const PURGE_CANDIDATES_QUERY: &str = "SELECT id, author_id, content, \
     EXISTS (SELECT 1 FROM attachments WHERE attachments.message_id = messages.id) \
     FROM messages WHERE channel_id = ? AND id >= ? ORDER BY id DESC LIMIT ?";

/// The ids, newest first, of at most `limit` messages of `channel_id` that `keep` accepts, among
/// its `scan_window` newest messages from `oldest_id` on. Rows are read one at a time and dropped,
/// so memory holds only the kept ids, and reading stops at the `limit`-th one.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn find_purge_candidates(
    database: &Database,
    channel_id: Snowflake,
    oldest_id: Snowflake,
    scan_window: u32,
    limit: usize,
    mut keep: impl FnMut(&PurgeCandidate) -> bool,
) -> Result<Vec<Snowflake>, MessageStorageError> {
    let (Some(channel_id), Some(oldest_id)) =
        (lookup_integer(channel_id), lookup_integer(oldest_id))
    else {
        return Ok(Vec::new());
    };
    let mut rows = sqlx::query_as::<_, (i64, i64, String, bool)>(PURGE_CANDIDATES_QUERY)
        .bind(channel_id)
        .bind(oldest_id)
        .bind(i64::from(scan_window))
        .fetch(database.readers());
    let mut ids = Vec::new();
    while ids.len() < limit
        && let Some((id, author_id, content, has_file)) = rows.try_next().await?
    {
        let candidate = PurgeCandidate {
            id: to_snowflake(id)?,
            author_id: to_snowflake(author_id)?,
            content,
            has_file,
        };
        if keep(&candidate) {
            ids.push(candidate.id);
        }
    }
    Ok(ids)
}

/// Messages a purge deletes per transaction: each also leaves the search index through FTS5's
/// secure-delete, about 0.3 ms per message in a database of a million (ADR-0029), so a batch holds
/// the writer for about 30 ms and other writes go in between.
const PURGED_MESSAGES_PER_TRANSACTION: usize = 100;

/// What a purge deleted: `ids` were committed even when `interrupted_by` says a later batch failed.
#[derive(Debug)]
pub(crate) struct PurgedMessages {
    pub(crate) ids: Vec<Snowflake>,
    pub(crate) interrupted_by: Option<MessageStorageError>,
}

/// Deletes the messages of `ids` still in `channel_id`, `PURGED_MESSAGES_PER_TRANSACTION` per
/// transaction, as `delete_message` does one: reactions, mentions, previews, polls, checklists and
/// attachment rows go by cascade, search rows by trigger, files with the orphan sweep. `audit` is
/// recorded with the first batch that deletes something and its `count` change raised by each
/// later one in that batch's transaction, so the log always says what was committed.
pub(crate) async fn purge_messages(
    database: &Database,
    channel_id: Snowflake,
    ids: &[Snowflake],
    mut audit: Option<NewAuditEntry>,
) -> PurgedMessages {
    let mut deleted = Vec::with_capacity(ids.len());
    let mut is_audit_written = false;
    for batch in ids.chunks(PURGED_MESSAGES_PER_TRANSACTION) {
        match purge_batch(
            database,
            channel_id,
            batch,
            audit.as_mut(),
            is_audit_written,
            deleted.len(),
        )
        .await
        {
            Ok(batch_deleted) => {
                is_audit_written |= !batch_deleted.is_empty();
                deleted.extend(batch_deleted);
            }
            Err(error) => {
                return PurgedMessages {
                    ids: deleted,
                    interrupted_by: Some(error),
                };
            }
        }
    }
    PurgedMessages {
        ids: deleted,
        interrupted_by: None,
    }
}

async fn purge_batch(
    database: &Database,
    channel_id: Snowflake,
    batch: &[Snowflake],
    audit: Option<&mut NewAuditEntry>,
    is_audit_written: bool,
    deleted_before: usize,
) -> Result<Vec<Snowflake>, MessageStorageError> {
    let mut transaction = database.writer().begin_with("BEGIN IMMEDIATE").await?;
    let deleted_ids: Vec<i64> = sqlx::query_scalar(
        "DELETE FROM messages WHERE channel_id = ? \
         AND id IN (SELECT value FROM json_each(?)) RETURNING id",
    )
    .bind(to_sqlite_integer(channel_id.raw())?)
    .bind(json_array_of_ids(batch))
    .fetch_all(&mut *transaction)
    .await?;
    if let Some(audit) = audit
        && !deleted_ids.is_empty()
    {
        audit.changes = vec![AuditChange {
            key: AuditChangeKey::Count,
            old_value: String::new(),
            new_value: (deleted_before + deleted_ids.len()).to_string(),
        }];
        if is_audit_written {
            update_audit_entry_changes(&mut transaction, audit.id, &audit.changes).await?;
        } else {
            insert_audit_entry(&mut transaction, audit).await?;
        }
    }
    transaction.commit().await?;
    let mut deleted: Vec<Snowflake> = deleted_ids
        .into_iter()
        .map(to_snowflake)
        .collect::<Result<_, _>>()?;
    // RETURNING follows no order: keep the batch's, newest first.
    deleted.sort_unstable_by(|left, right| right.cmp(left));
    Ok(deleted)
}

/// What pinning a message did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PinOutcome {
    Pinned(Box<StoredMessage>),
    AlreadyPinned,
    /// The channel already holds the maximum number of pins.
    LimitReached,
    /// Deleted meanwhile, or never in this channel.
    MessageNotFound,
}

/// Pins the message unless it already is or the channel is full, and records `audit` in the same
/// transaction when it pinned.
///
/// # Errors
/// Fails on database errors. Nothing is written then.
pub(crate) async fn pin_message(
    database: &Database,
    channel_id: Snowflake,
    message_id: Snowflake,
    pinned_at_unix_milliseconds: u64,
    maximum_pins_per_channel: u32,
    audit: Option<&NewAuditEntry>,
) -> Result<PinOutcome, MessageStorageError> {
    let channel_id = to_sqlite_integer(channel_id.raw())?;
    let message_id = to_sqlite_integer(message_id.raw())?;
    // Immediate: the count and the update must see the same pins as concurrent pins.
    let mut transaction = database.writer().begin_with("BEGIN IMMEDIATE").await?;
    let pinned_at: Option<Option<i64>> = sqlx::query_scalar(
        "SELECT pinned_at_unix_milliseconds FROM messages WHERE id = ? AND channel_id = ?",
    )
    .bind(message_id)
    .bind(channel_id)
    .fetch_optional(&mut *transaction)
    .await?;
    match pinned_at {
        None => return Ok(PinOutcome::MessageNotFound),
        Some(Some(_)) => return Ok(PinOutcome::AlreadyPinned),
        Some(None) => {}
    }
    let pin_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messages \
         WHERE channel_id = ? AND pinned_at_unix_milliseconds IS NOT NULL",
    )
    .bind(channel_id)
    .fetch_one(&mut *transaction)
    .await?;
    if pin_count >= i64::from(maximum_pins_per_channel) {
        return Ok(PinOutcome::LimitReached);
    }
    let row: MessageRow = sqlx::query_as(concat!(
        "UPDATE messages SET pinned_at_unix_milliseconds = ? WHERE id = ? ",
        returning_message_columns!()
    ))
    .bind(to_sqlite_integer(pinned_at_unix_milliseconds)?)
    .bind(message_id)
    .fetch_one(&mut *transaction)
    .await?;
    if let Some(audit) = audit {
        insert_audit_entry(&mut transaction, audit).await?;
    }
    transaction.commit().await?;
    Ok(PinOutcome::Pinned(Box::new(message_from_row(row)?)))
}

/// Unpins the message and records `audit` in the same transaction; `None` when it was not pinned
/// (or is gone), and then nothing is written.
///
/// # Errors
/// Fails on database errors. Nothing is written then.
pub(crate) async fn unpin_message(
    database: &Database,
    channel_id: Snowflake,
    message_id: Snowflake,
    audit: Option<&NewAuditEntry>,
) -> Result<Option<StoredMessage>, MessageStorageError> {
    let mut transaction = database.writer().begin_with("BEGIN IMMEDIATE").await?;
    let row: Option<MessageRow> = sqlx::query_as(concat!(
        "UPDATE messages SET pinned_at_unix_milliseconds = NULL \
         WHERE id = ? AND channel_id = ? AND pinned_at_unix_milliseconds IS NOT NULL ",
        returning_message_columns!()
    ))
    .bind(to_sqlite_integer(message_id.raw())?)
    .bind(to_sqlite_integer(channel_id.raw())?)
    .fetch_optional(&mut *transaction)
    .await?;
    if row.is_some()
        && let Some(audit) = audit
    {
        insert_audit_entry(&mut transaction, audit).await?;
    }
    transaction.commit().await?;
    row.map(message_from_row).transpose()
}

/// The channel's pinned messages, the most recently pinned first.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn list_pinned_messages(
    database: &Database,
    channel_id: Snowflake,
    limit: u32,
) -> Result<Vec<StoredMessage>, MessageStorageError> {
    let rows: Vec<MessageRow> = sqlx::query_as(concat!(
        select_message_columns!(),
        "WHERE messages.channel_id = ? AND messages.pinned_at_unix_milliseconds IS NOT NULL \
         ORDER BY messages.pinned_at_unix_milliseconds DESC, messages.id DESC LIMIT ?"
    ))
    .bind(to_sqlite_integer(channel_id.raw())?)
    .bind(i64::from(limit))
    .fetch_all(database.readers())
    .await?;
    rows.into_iter().map(message_from_row).collect()
}

/// Moves the user's read position forward only: an older acknowledgement arriving late never
/// marks read messages unread again.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn advance_read_state(
    database: &Database,
    user_id: Snowflake,
    channel_id: Snowflake,
    last_read_message_id: Snowflake,
) -> Result<(), MessageStorageError> {
    sqlx::query(
        "INSERT INTO read_states (user_id, channel_id, last_read_message_id) VALUES (?, ?, ?) \
         ON CONFLICT (user_id, channel_id) DO UPDATE \
         SET last_read_message_id = MAX(last_read_message_id, excluded.last_read_message_id)",
    )
    .bind(to_sqlite_integer(user_id.raw())?)
    .bind(to_sqlite_integer(channel_id.raw())?)
    .bind(to_sqlite_integer(last_read_message_id.raw())?)
    .execute(database.writer())
    .await?;
    Ok(())
}

/// Read positions in channels of guilds the user is still a member of.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn list_read_states(
    database: &Database,
    user_id: Snowflake,
) -> Result<Vec<(Snowflake, Snowflake)>, MessageStorageError> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT read_states.channel_id, read_states.last_read_message_id FROM read_states \
         JOIN channels ON channels.id = read_states.channel_id \
         WHERE read_states.user_id = ? AND (\
             EXISTS (SELECT 1 FROM guild_members WHERE guild_members.guild_id = channels.guild_id \
                 AND guild_members.user_id = read_states.user_id) \
             OR EXISTS (SELECT 1 FROM direct_message_participants \
                 WHERE direct_message_participants.channel_id = channels.id \
                 AND direct_message_participants.user_id = read_states.user_id))",
    )
    .bind(to_sqlite_integer(user_id.raw())?)
    .fetch_all(database.readers())
    .await?;
    rows.into_iter()
        .map(|(channel_id, message_id)| Ok((to_snowflake(channel_id)?, to_snowflake(message_id)?)))
        .collect()
}

/// The newest message of each of `channel_ids` that has one.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn last_message_ids(
    database: &Database,
    channel_ids: &[Snowflake],
) -> Result<Vec<(Snowflake, Snowflake)>, MessageStorageError> {
    // One index seek per channel on `messages_by_channel_id`.
    let rows: Vec<(i64, Option<i64>)> = sqlx::query_as(
        "SELECT channel.value, \
         (SELECT MAX(messages.id) FROM messages WHERE messages.channel_id = channel.value) \
         FROM json_each(?) AS channel",
    )
    .bind(json_array_of_ids(channel_ids))
    .fetch_all(database.readers())
    .await?;
    rows.into_iter()
        .filter_map(|(channel_id, last)| last.map(|last| (channel_id, last)))
        .map(|(channel_id, last)| Ok((to_snowflake(channel_id)?, to_snowflake(last)?)))
        .collect()
}

/// `?1` the user, `?2` the channel ids as a JSON array, `?3` the cap; one row per channel. The
/// read position and the channel's guild are read once per channel; a conversation has no
/// guild, so no role row matches there. Each branch is capped before the union, so a channel
/// full of old role mentions costs at most `?3` rows per branch: the role list is one `IN` so
/// the search uses the whole primary key `(channel_id, role_id, message_id)`. `pub(crate)` for
/// its query-plan test.
pub(crate) const UNREAD_MENTION_COUNTS_QUERY: &str = "SELECT place.channel_id, \
    (SELECT COUNT(*) FROM ( \
        SELECT message_id FROM (SELECT message_id FROM message_mentions \
            WHERE user_id = ?1 AND channel_id = place.channel_id \
            AND message_id > place.read_position LIMIT ?3) \
        UNION \
        SELECT message_id FROM (SELECT message_id FROM message_role_mentions \
            WHERE channel_id = place.channel_id AND message_id > place.read_position \
            AND role_id IN (SELECT place.guild_id UNION ALL SELECT role_id FROM member_roles \
                WHERE guild_id = place.guild_id AND user_id = ?1) \
            AND (SELECT author_id FROM messages WHERE id = message_id) != ?1 \
            LIMIT ?3) \
        LIMIT ?3)) \
    FROM (SELECT channel.value AS channel_id, \
        (SELECT guild_id FROM channels WHERE id = channel.value) AS guild_id, \
        COALESCE((SELECT last_read_message_id FROM read_states \
            WHERE user_id = ?1 AND channel_id = channel.value), 0) AS read_position \
        FROM json_each(?2) AS channel) AS place";

/// How many messages after the user's read position mention them, by name or through a role
/// they hold or `@everyone` (ADR-0040), in each of `channel_ids`, counted up to `limit`: at most
/// `limit` rows of each mention table per channel. The user's own messages never count.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn unread_mention_counts(
    database: &Database,
    user_id: Snowflake,
    channel_ids: &[Snowflake],
    limit: u32,
) -> Result<Vec<(Snowflake, u32)>, MessageStorageError> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(UNREAD_MENTION_COUNTS_QUERY)
        .bind(to_sqlite_integer(user_id.raw())?)
        .bind(json_array_of_ids(channel_ids))
        .bind(i64::from(limit))
        .fetch_all(database.readers())
        .await?;
    counts_from_rows(rows)
}

/// How many messages from others, people the user blocked aside, follow the user's read position
/// in each of `channel_ids`, counted up to `limit`.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn unread_counts_from_others(
    database: &Database,
    user_id: Snowflake,
    channel_ids: &[Snowflake],
    limit: u32,
) -> Result<Vec<(Snowflake, u32)>, MessageStorageError> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT channel.value, (SELECT COUNT(*) FROM (SELECT 1 FROM messages \
             WHERE channel_id = channel.value AND author_id != ?1 \
             AND author_id NOT IN (SELECT other_user_id FROM relationships \
                 WHERE user_id = ?1 AND kind = 'blocked') \
             AND id > COALESCE((SELECT last_read_message_id FROM read_states \
                 WHERE user_id = ?1 AND channel_id = channel.value), 0) \
             LIMIT ?3)) \
         FROM json_each(?2) AS channel",
    )
    .bind(to_sqlite_integer(user_id.raw())?)
    .bind(json_array_of_ids(channel_ids))
    .bind(i64::from(limit))
    .fetch_all(database.readers())
    .await?;
    counts_from_rows(rows)
}

fn counts_from_rows(rows: Vec<(i64, i64)>) -> Result<Vec<(Snowflake, u32)>, MessageStorageError> {
    rows.into_iter()
        .map(|(channel_id, count)| {
            Ok((to_snowflake(channel_id)?, convert_integer::<_, u32>(count)?))
        })
        .collect()
}

/// Id, username and display name of every member of the guild, to find who a message mentions.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn mentionable_members_of_guild(
    database: &Database,
    guild_id: Snowflake,
) -> Result<Vec<(Snowflake, String, String)>, MessageStorageError> {
    let rows: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT users.id, users.username, users.display_name FROM guild_members \
         JOIN users ON users.id = guild_members.user_id WHERE guild_members.guild_id = ? \
         ORDER BY users.id",
    )
    .bind(to_sqlite_integer(guild_id.raw())?)
    .fetch_all(database.readers())
    .await?;
    rows.into_iter()
        .map(|(id, username, display_name)| Ok((to_snowflake(id)?, username, display_name)))
        .collect()
}

/// Id, username and display name of each of `user_ids`.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn mentionable_users(
    database: &Database,
    user_ids: &[Snowflake],
) -> Result<Vec<(Snowflake, String, String)>, MessageStorageError> {
    let rows: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT id, username, display_name FROM users WHERE id IN (SELECT value FROM json_each(?)) \
         ORDER BY id",
    )
    .bind(json_array_of_ids(user_ids))
    .fetch_all(database.readers())
    .await?;
    rows.into_iter()
        .map(|(id, username, display_name)| Ok((to_snowflake(id)?, username, display_name)))
        .collect()
}
