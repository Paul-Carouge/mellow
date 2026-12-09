//! Embedded, forward-only schema migrations, preceded by an encrypted snapshot whenever an
//! existing database is about to change (ARCHITECTURE.md §4.3, ADR-0003).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use sqlx::SqlitePool;

use super::Database;
use sqlx::migrate::Migrator;

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

#[derive(Debug, thiserror::Error)]
pub enum MigrationError {
    #[error("cannot create the backup directory {path}")]
    CannotCreateBackupDirectory {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("a pre-migration backup already exists at {path}; move it away before retrying")]
    BackupAlreadyExists { path: PathBuf },
    #[error("the pre-migration backup to {path} failed; no migration was applied")]
    BackupFailed {
        path: PathBuf,
        #[source]
        source: sqlx::Error,
    },
    #[error("the backup path {path} is not valid UTF-8, which SQLite cannot use")]
    NonUtf8BackupPath { path: PathBuf },
    #[error("database error while checking migrations")]
    Database(#[from] sqlx::Error),
    #[error("migration failed")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error(
        "the database is older than this binary ({count} migrations pending): restart the server \
         first, it migrates the database"
    )]
    Pending { count: usize },
    #[error("cannot give older accounts their unique name and friend code")]
    AccountNames(#[source] Box<crate::storage::accounts::AccountStorageError>),
}

/// What happened, for the startup log line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationOutcome {
    pub applied_versions: Vec<i64>,
    pub backup_path: Option<PathBuf>,
}

/// Applies pending migrations. If the database already holds data, first writes a consistent,
/// encrypted copy to `backup_directory/pre-migration-<first pending version>.db`.
///
/// Always runs sqlx's own checks, even with nothing pending, so a database written by a newer
/// binary (after a rollback) or an edited migration is refused instead of served.
///
/// # Errors
/// Nothing is migrated if the database is in a state sqlx would reject or the backup fails.
pub async fn migrate_with_backup(
    database: &Database,
    backup_directory: &Path,
) -> Result<MigrationOutcome, MigrationError> {
    let pool = database.writer();
    let pending_versions = pending_migration_versions(pool).await?;
    if !pending_versions.is_empty() {
        // Warn level, so it shows even with quiet logs: an older server refuses the database
        // from here on, and whoever updates must know before a failure (ADR-0018).
        tracing::warn!(pending_versions = ?pending_versions, "database migration starting");
    }
    let backup_path = match pending_versions.first() {
        Some(&first_pending_version) if database_has_user_tables(pool).await? => {
            Some(write_backup(pool, backup_directory, first_pending_version).await?)
        }
        _ => None,
    };
    MIGRATOR.run(pool).await?;
    // Migration 0041's data half: SQLite cannot fold Unicode names (ADR-0048).
    let named_accounts =
        crate::storage::account_names::give_names_and_friend_codes_to_older_accounts(database)
            .await
            .map_err(|error| MigrationError::AccountNames(Box::new(error)))?;
    if named_accounts > 0 {
        tracing::warn!(
            named_accounts,
            "accounts given a unique name and a friend code"
        );
    }
    Ok(MigrationOutcome {
        applied_versions: pending_versions,
        backup_path,
    })
}

/// Checks the database is at this binary's schema, changing nothing: for commands that run beside
/// the server, which alone migrates (an older server still running would otherwise serve a schema
/// it does not know).
///
/// # Errors
/// `Pending` when migrations wait, and every refusal `migrate_with_backup` makes.
pub async fn ensure_no_pending_migration(database: &Database) -> Result<(), MigrationError> {
    let count = pending_migration_versions(database.writer()).await?.len();
    if count > 0 {
        return Err(MigrationError::Pending { count });
    }
    Ok(())
}

/// The versions this binary would apply, after refusing a database that a newer binary or an
/// edited migration wrote.
async fn pending_migration_versions(pool: &SqlitePool) -> Result<Vec<i64>, MigrationError> {
    let applied_versions = applied_migration_versions(pool).await?;
    reject_unknown_or_failed_migrations(&applied_versions)?;
    let applied_version_numbers: BTreeSet<i64> = applied_versions
        .iter()
        .map(|applied| applied.version)
        .collect();
    Ok(MIGRATOR
        .iter()
        .map(|migration| migration.version)
        .filter(|version| !applied_version_numbers.contains(version))
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AppliedMigration {
    version: i64,
    succeeded: bool,
}

async fn applied_migration_versions(
    pool: &SqlitePool,
) -> Result<Vec<AppliedMigration>, sqlx::Error> {
    let has_migration_table: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = '_sqlx_migrations')",
    )
    .fetch_one(pool)
    .await?;
    if !has_migration_table {
        return Ok(Vec::new());
    }
    let rows: Vec<(i64, bool)> = sqlx::query_as("SELECT version, success FROM _sqlx_migrations")
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(version, succeeded)| AppliedMigration { version, succeeded })
        .collect())
}

/// The same checks `Migrator::run` makes, done before the backup so a doomed run writes nothing.
fn reject_unknown_or_failed_migrations(
    applied_versions: &[AppliedMigration],
) -> Result<(), sqlx::migrate::MigrateError> {
    for applied in applied_versions {
        if !applied.succeeded {
            return Err(sqlx::migrate::MigrateError::Dirty(applied.version));
        }
        if !MIGRATOR
            .iter()
            .any(|migration| migration.version == applied.version)
        {
            return Err(sqlx::migrate::MigrateError::VersionMissing(applied.version));
        }
    }
    Ok(())
}

async fn database_has_user_tables(pool: &SqlitePool) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%')",
    )
    .fetch_one(pool)
    .await
}

async fn write_backup(
    pool: &SqlitePool,
    backup_directory: &Path,
    first_pending_version: i64,
) -> Result<PathBuf, MigrationError> {
    crate::storage::create_private_directory(backup_directory).map_err(|source| {
        MigrationError::CannotCreateBackupDirectory {
            path: backup_directory.to_path_buf(),
            source,
        }
    })?;
    let backup_path = backup_directory.join(format!("pre-migration-{first_pending_version}.db"));
    if backup_path.exists() {
        return Err(MigrationError::BackupAlreadyExists { path: backup_path });
    }
    // Written under a temporary name and renamed once complete, so an interrupted backup
    // (full disk, killed process) never looks like a valid one.
    let partial_path = backup_path.with_extension("db.partial");
    let backup_failed = |source| MigrationError::BackupFailed {
        path: backup_path.clone(),
        source,
    };
    if partial_path.exists() {
        std::fs::remove_file(&partial_path)
            .map_err(|error| backup_failed(sqlx::Error::Io(error)))?;
    }
    let partial_path_text = partial_path
        .to_str()
        .ok_or_else(|| MigrationError::NonUtf8BackupPath {
            path: partial_path.clone(),
        })?
        .to_owned();
    // `VACUUM INTO` writes a consistent copy; SQLCipher encrypts it with the same key. The path is
    // bound as a parameter, never spliced into the SQL.
    sqlx::query("VACUUM INTO ?")
        .bind(partial_path_text)
        .execute(pool)
        .await
        .map_err(backup_failed)?;
    std::fs::rename(&partial_path, &backup_path)
        .map_err(|error| backup_failed(sqlx::Error::Io(error)))?;
    Ok(backup_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{DatabaseKey, attachments, messages, open_encrypted_database};
    use mellow_protocol::{MessageCall, Snowflake};

    const SQLITE_PLAINTEXT_HEADER: &[u8] = b"SQLite format 3\0";

    fn test_key() -> DatabaseKey {
        DatabaseKey::from_bytes([9; 32])
    }

    #[tokio::test]
    async fn fresh_database_is_migrated_without_a_backup_and_rerunning_is_a_no_op() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        let backups = directory.path().join("backups");

        let first_run = migrate_with_backup(&database, &backups).await.unwrap();
        let every_version: Vec<i64> = MIGRATOR.iter().map(|migration| migration.version).collect();
        assert_eq!(first_run.applied_versions, every_version);
        assert_eq!(first_run.backup_path, None);

        let second_run = migrate_with_backup(&database, &backups).await.unwrap();
        assert_eq!(second_run.applied_versions, Vec::<i64>::new());
        database.close().await;
        assert!(!backups.exists());
    }

    #[tokio::test]
    async fn channel_deletions_find_read_states_and_attachments_by_index() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let mut plans = Vec::new();
        // What the cascades of a channel deletion look up.
        for lookup in [
            "EXPLAIN QUERY PLAN SELECT 1 FROM read_states WHERE channel_id = 1",
            "EXPLAIN QUERY PLAN SELECT 1 FROM attachments WHERE channel_id = 1",
        ] {
            let rows: Vec<(i64, i64, i64, String)> = sqlx::query_as(lookup)
                .fetch_all(database.writer())
                .await
                .unwrap();
            plans.push(
                rows.into_iter()
                    .map(|row| row.3)
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        database.close().await;

        assert!(
            plans[0].contains("read_states_by_channel_id"),
            "{}",
            plans[0]
        );
        assert!(
            plans[1].contains("attachments_by_channel_id"),
            "{}",
            plans[1]
        );
    }

    #[tokio::test]
    async fn the_upload_quota_is_summed_from_an_index_and_existing_attachments_keep_their_rows() {
        const LAST_VERSION_WITHOUT_UPLOADER_INDEX: i64 = 23;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_UPLOADER_INDEX, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) VALUES (30, 20, 1, 'files'); \
             INSERT INTO attachments (id, channel_id, uploader_id, message_id, file_name, \
             content_type, size_bytes, created_at_unix_milliseconds) \
             VALUES (40, 20, 1, 30, 'a.png', 'image/png', 3, 0), \
             (41, 20, 1, NULL, 'b.txt', 'application/octet-stream', 5, 0), \
             (42, 20, 2, NULL, 'c.txt', 'application/octet-stream', 7, 0);",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let plan_query = format!(
            "EXPLAIN QUERY PLAN {}",
            attachments::STORED_BYTES_OF_UPLOADER_QUERY
        );
        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(plan_query))
            .bind(1_i64)
            .fetch_all(database.writer())
            .await
            .unwrap();
        let ada_total = attachments::stored_bytes_of_uploader(&database, Snowflake::from_raw(1))
            .await
            .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_UPLOADER_INDEX + 1))
        );
        let plan = plan
            .into_iter()
            .map(|row| row.3)
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            plan.contains("SEARCH")
                && plan.contains("COVERING INDEX attachments_uploaded_by_uploader_id"),
            "{plan}"
        );
        assert_eq!(ada_total, 8, "sent and unsent uploads both count");
    }

    #[tokio::test]
    async fn existing_pictures_are_not_compressed_again_and_new_ones_are_queued_from_an_index() {
        const LAST_VERSION_WITHOUT_OPTIMIZATION_ATTEMPTS: i64 = 24;
        const ATTACHMENT_ROWS: &str = "SELECT id, content_type, size_bytes FROM attachments \
             ORDER BY id";
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(
                LAST_VERSION_WITHOUT_OPTIMIZATION_ATTEMPTS,
                database.writer(),
            )
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) VALUES (30, 20, 1, 'files'); \
             INSERT INTO attachments (id, channel_id, uploader_id, message_id, file_name, \
             content_type, size_bytes, created_at_unix_milliseconds) \
             VALUES (40, 20, 1, 30, 'a.png', 'image/png', 3, 100), \
             (41, 20, 1, 30, 'b.gif', 'image/gif', 5, 100), \
             (42, 20, 1, 30, 'c.jpg', 'image/jpeg', 7, 100), \
             (43, 20, 1, 30, 'd.webp', 'image/webp', 11, 100);",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let rows_before: Vec<(i64, String, i64)> = sqlx::query_as(ATTACHMENT_ROWS)
            .fetch_all(database.writer())
            .await
            .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let rows_after: Vec<(i64, String, i64)> = sqlx::query_as(ATTACHMENT_ROWS)
            .fetch_all(database.writer())
            .await
            .unwrap();
        // Migration 0026: sizes are only learnt at upload; older rows keep the clients' fallback.
        let (rows_without_dimensions,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM attachments WHERE width IS NULL AND height IS NULL",
        )
        .fetch_one(database.writer())
        .await
        .unwrap();
        let awaiting_after_migration =
            attachments::newest_attachments_awaiting_optimization(&database, 64)
                .await
                .unwrap();
        // Uploads made after the update start untried, as the upload route writes them.
        sqlx::raw_sql(
            "INSERT INTO attachments (id, channel_id, uploader_id, message_id, file_name, \
             content_type, size_bytes, created_at_unix_milliseconds) \
             VALUES (50, 20, 1, 30, 'e.png', 'image/png', 3, 200), \
             (51, 20, 1, 30, 'f.gif', 'image/gif', 5, 200), \
             (52, 20, 1, 30, 'g.jpg', 'image/jpeg', 7, 200), \
             (53, 20, 1, 30, 'h.webp', 'image/webp', 11, 200);",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let awaiting_after_uploads =
            attachments::newest_attachments_awaiting_optimization(&database, 64)
                .await
                .unwrap();
        let plan_query = format!(
            "EXPLAIN QUERY PLAN {}",
            attachments::ATTACHMENTS_AWAITING_OPTIMIZATION_QUERY
        );
        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(plan_query))
            .bind(64_i64)
            .fetch_all(database.writer())
            .await
            .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_OPTIMIZATION_ATTEMPTS + 1))
        );
        assert_eq!(rows_after, rows_before);
        assert_eq!(rows_without_dimensions, 4);
        assert_eq!(awaiting_after_migration, Vec::<Snowflake>::new());
        assert_eq!(
            awaiting_after_uploads,
            vec![
                Snowflake::from_raw(53),
                Snowflake::from_raw(52),
                Snowflake::from_raw(51),
                Snowflake::from_raw(50)
            ]
        );
        let plan = plan
            .into_iter()
            .map(|row| row.3)
            .collect::<Vec<_>>()
            .join(" ");
        assert!(plan.contains("attachments_awaiting_optimization"), "{plan}");
    }

    #[tokio::test]
    async fn pictures_stored_before_adr_0033_wait_for_recompression_and_new_ones_do_not() {
        const LAST_VERSION_BEFORE_RECOMPRESSION: i64 = 28;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_BEFORE_RECOMPRESSION, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) VALUES (30, 20, 1, 'files'); \
             INSERT INTO attachments (id, channel_id, uploader_id, message_id, file_name, \
             content_type, size_bytes, created_at_unix_milliseconds) \
             VALUES (40, 20, 1, 30, 'a.png', 'image/png', 300, 100), \
             (41, 20, 1, 30, 'notes.txt', 'text/plain', 5, 100); \
             INSERT INTO profile_images (id, user_id, still_id, size_bytes, \
             created_at_unix_milliseconds) VALUES (50, 1, NULL, 700, 0); \
             UPDATE users SET avatar_id = 50 WHERE id = 1; \
             INSERT INTO guild_images (id, guild_id, channel_id, still_id, size_bytes, \
             created_at_unix_milliseconds) VALUES (60, 10, NULL, NULL, 90, 0), \
             (61, 10, NULL, NULL, 7, 0); \
             INSERT INTO guild_emojis (id, guild_id, name) VALUES (61, 10, 'wave');",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let waiting = crate::storage::image_recompression::pictures_to_recompress(&database)
            .await
            .unwrap();
        let picture = attachments::find_attachment(&database, Snowflake::from_raw(40))
            .await
            .unwrap()
            .unwrap();
        // Rows written after the update are stored by today's pipeline.
        sqlx::raw_sql(
            "INSERT INTO attachments (id, channel_id, uploader_id, message_id, file_name, \
             content_type, size_bytes, created_at_unix_milliseconds) \
             VALUES (42, 20, 1, 30, 'b.png', 'image/png', 300, 200); \
             INSERT INTO profile_images (id, user_id, still_id, size_bytes, \
             created_at_unix_milliseconds) VALUES (51, 1, NULL, 70, 0); \
             INSERT INTO guild_images (id, guild_id, channel_id, still_id, size_bytes, \
             created_at_unix_milliseconds) VALUES (62, 10, NULL, NULL, 9, 0);",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let waiting_after_uploads =
            crate::storage::image_recompression::pictures_to_recompress(&database)
                .await
                .unwrap();
        let is_requested =
            crate::storage::image_recompression::is_recompression_requested(&database)
                .await
                .unwrap();
        let latest_backup = crate::storage::backups::latest_completed_backup(&database)
            .await
            .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_BEFORE_RECOMPRESSION + 1))
        );
        let pictures = |count, stored_bytes| crate::storage::image_recompression::WaitingPictures {
            count,
            stored_bytes,
        };
        assert_eq!(waiting.attachments, pictures(1, 300), "pictures only");
        assert_eq!(waiting.profile_images, pictures(1, 700));
        assert_eq!(waiting.icons, pictures(1, 90), "custom emoji are left out");
        assert_eq!(waiting_after_uploads, waiting);
        assert_eq!(
            picture.file_id, picture.id,
            "an existing file keeps its place"
        );
        assert!(!is_requested, "an update never starts a recompression");
        assert_eq!(latest_backup, None);
    }

    #[tokio::test]
    async fn pictures_stored_once_an_earlier_release_ran_migration_0027_do_not_wait() {
        const ADR_0033_MIGRATION: i64 = 27;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(ADR_0033_MIGRATION - 1, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) VALUES (30, 20, 1, 'files'); \
             INSERT INTO attachments (id, channel_id, uploader_id, message_id, file_name, \
             content_type, size_bytes, created_at_unix_milliseconds) \
             VALUES (40, 20, 1, 30, 'old.png', 'image/png', 300, 1767225599000); \
             INSERT INTO profile_images (id, user_id, still_id, size_bytes, \
             created_at_unix_milliseconds) VALUES (50, 1, NULL, 700, 1767225599000); \
             INSERT INTO guild_images (id, guild_id, channel_id, still_id, size_bytes, \
             created_at_unix_milliseconds) VALUES (60, 10, NULL, NULL, 90, 1767225599000);",
        )
        .execute(database.writer())
        .await
        .unwrap();
        MIGRATOR
            .run_to(ADR_0033_MIGRATION, database.writer())
            .await
            .unwrap();
        // Released on its own on 2026-01-01; pictures stored afterwards went through ADR-0033.
        sqlx::raw_sql(
            "UPDATE _sqlx_migrations SET installed_on = '2026-01-01 00:00:00' WHERE version = 27; \
             INSERT INTO attachments (id, channel_id, uploader_id, message_id, file_name, \
             content_type, size_bytes, created_at_unix_milliseconds) \
             VALUES (41, 20, 1, 30, 'new.avif', 'image/avif', 30, 1767225600000), \
             (42, 20, 1, 30, 'new.jpg', 'image/jpeg', 40, 1767225601000); \
             INSERT INTO profile_images (id, user_id, still_id, size_bytes, \
             created_at_unix_milliseconds) VALUES (51, 1, NULL, 70, 1767225601000); \
             INSERT INTO guild_images (id, guild_id, channel_id, still_id, size_bytes, \
             created_at_unix_milliseconds) VALUES (61, 10, NULL, NULL, 9, 1767225601000);",
        )
        .execute(database.writer())
        .await
        .unwrap();

        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let waiting = crate::storage::image_recompression::pictures_to_recompress(&database)
            .await
            .unwrap();
        database.close().await;

        let pictures = |count, stored_bytes| crate::storage::image_recompression::WaitingPictures {
            count,
            stored_bytes,
        };
        assert_eq!(waiting.attachments, pictures(1, 300));
        assert_eq!(waiting.profile_images, pictures(1, 700));
        assert_eq!(waiting.icons, pictures(1, 90));
    }

    #[tokio::test]
    async fn existing_data_is_backed_up_encrypted_before_migrating() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        sqlx::query("CREATE TABLE legacy (value TEXT)")
            .execute(database.writer())
            .await
            .unwrap();
        sqlx::query("INSERT INTO legacy VALUES ('kept')")
            .execute(database.writer())
            .await
            .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        database.close().await;

        let backup_path = outcome.backup_path.unwrap();
        assert!(backup_path.ends_with("pre-migration-1.db"));
        assert!(!backup_path.with_extension("db.partial").exists());
        assert!(
            !std::fs::read(&backup_path)
                .unwrap()
                .starts_with(SQLITE_PLAINTEXT_HEADER)
        );
        let backup = open_encrypted_database(&backup_path, &test_key())
            .await
            .unwrap();
        let value: String = sqlx::query_scalar("SELECT value FROM legacy")
            .fetch_one(backup.writer())
            .await
            .unwrap();
        backup.close().await;
        assert_eq!(value, "kept");
    }

    #[tokio::test]
    async fn messages_written_before_nonces_were_stored_survive_the_migration() {
        const LAST_VERSION_WITHOUT_NONCES: i64 = 3;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_NONCES, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (2, 'Club', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (3, 2, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) \
             VALUES (4, 3, 1, 'hello'), (5, 3, 1, 'again');",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let messages: Vec<(i64, String, Option<String>)> =
            sqlx::query_as("SELECT id, content, nonce FROM messages ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_NONCES + 1))
        );
        assert_eq!(
            messages,
            [(4, "hello".to_owned(), None), (5, "again".to_owned(), None)]
        );
    }

    #[tokio::test]
    async fn guilds_created_before_named_roles_keep_their_everyone_role() {
        const LAST_VERSION_WITHOUT_MEMBER_ROLES: i64 = 4;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_MEMBER_ROLES, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO roles (id, guild_id, name, permissions, position) \
             VALUES (10, 10, '@everyone', 1610, 0); \
             INSERT INTO guild_members (guild_id, user_id, joined_at_unix_milliseconds) \
             VALUES (10, 1, 0), (10, 2, 0);",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let everyone: (String, i64, i64, i64) =
            sqlx::query_as("SELECT name, permissions, position, color FROM roles WHERE id = 10")
                .fetch_one(database.writer())
                .await
                .unwrap();
        sqlx::raw_sql(
            "INSERT INTO roles (id, guild_id, name, permissions, position) \
             VALUES (11, 10, 'Moderator', 0, 1); \
             INSERT INTO member_roles (guild_id, user_id, role_id) VALUES (10, 2, 11); \
             DELETE FROM guild_members WHERE guild_id = 10 AND user_id = 2;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let assignments_after_leaving: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM member_roles")
                .fetch_one(database.writer())
                .await
                .unwrap();
        let assignment_of_non_member =
            sqlx::query("INSERT INTO member_roles (guild_id, user_id, role_id) VALUES (10, 2, 11)")
                .execute(database.writer())
                .await;
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_MEMBER_ROLES + 1))
        );
        // Migrations 0012, 0022, 0023, 0033, 0038 and 0040 add ADD_REACTIONS (1 << 16), CONNECT and
        // SPEAK (1 << 18 and 1 << 19), USE_SOUNDBOARD (1 << 20), STREAM (1 << 21), SEND_POLLS
        // (1 << 22) and SEND_CHECKLISTS (1 << 23) to every @everyone role.
        assert_eq!(
            everyone,
            (
                "@everyone".to_owned(),
                0x064a | 0x1_0000 | 0xC_0000 | 0x10_0000 | 0x20_0000 | 0x40_0000 | 0x80_0000,
                0,
                0
            )
        );
        assert_eq!(
            assignments_after_leaving, 0,
            "leaving drops the member's roles"
        );
        assert!(assignment_of_non_member.is_err(), "only members hold roles");
    }

    #[tokio::test]
    async fn channels_created_before_overwrites_keep_their_messages_and_accept_overwrites() {
        const LAST_VERSION_WITHOUT_OVERWRITES: i64 = 5;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_OVERWRITES, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO roles (id, guild_id, name, permissions, position) \
             VALUES (10, 10, '@everyone', 1610, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) VALUES (30, 20, 1, 'hello');",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO channel_permission_overwrites (channel_id, target_id, target_kind, allow, deny) \
             VALUES (20, 10, 'role', 0, 2)",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let both_allowed_and_denied = sqlx::query(
            "INSERT INTO channel_permission_overwrites (channel_id, target_id, target_kind, allow, deny) \
             VALUES (20, 1, 'member', 2, 2)",
        )
        .execute(database.writer())
        .await;
        sqlx::query("DELETE FROM channels WHERE id = 20")
            .execute(database.writer())
            .await
            .unwrap();
        let overwrites_left: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM channel_permission_overwrites")
                .fetch_one(database.writer())
                .await
                .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_OVERWRITES + 1))
        );
        assert!(
            both_allowed_and_denied.is_err(),
            "allow and deny never share a bit"
        );
        assert_eq!(
            overwrites_left, 0,
            "deleting a channel drops its overwrites"
        );
    }

    #[tokio::test]
    async fn bans_are_dropped_with_their_guild() {
        const LAST_VERSION_WITHOUT_BANS: i64 = 6;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_BANS, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0), (11, 'Other', 1, 0);",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO bans (guild_id, user_id, reason, banned_by, created_at_unix_milliseconds) \
             VALUES (10, 2, 'spam', 1, 0), (11, 2, '', 1, 0); \
             DELETE FROM guilds WHERE id = 11;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let bans: Vec<(i64, String)> =
            sqlx::query_as("SELECT guild_id, reason FROM bans ORDER BY guild_id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_BANS + 1))
        );
        assert_eq!(
            bans,
            [(10, "spam".to_owned())],
            "a deleted guild drops its bans"
        );
    }

    #[tokio::test]
    async fn audit_entries_follow_their_guild_and_outlive_their_actor() {
        const LAST_VERSION_WITHOUT_AUDIT_LOG: i64 = 7;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_AUDIT_LOG, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0), (11, 'Other', 1, 0);",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO audit_log (id, guild_id, actor_id, action, target_id) \
             VALUES (100, 10, 2, 'member_kick', 1), (101, 11, 1, 'role_create', 5); \
             DELETE FROM guilds WHERE id = 11; \
             DELETE FROM users WHERE id = 2;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let entries: Vec<(i64, Option<i64>)> =
            sqlx::query_as("SELECT id, actor_id FROM audit_log ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_AUDIT_LOG + 1))
        );
        assert_eq!(
            entries,
            [(100, None)],
            "kept without its deleted actor; gone with its guild"
        );
    }

    #[tokio::test]
    async fn guild_channels_and_their_messages_survive_and_conversations_follow_their_users() {
        const LAST_VERSION_WITHOUT_CONVERSATIONS: i64 = 8;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_CONVERSATIONS, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) \
             VALUES (30, 20, 1, 'hello');",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (21, NULL, 'direct_message', '', 0); \
             INSERT INTO direct_message_participants (channel_id, user_id) VALUES (21, 1), (21, 2); \
             INSERT INTO direct_message_pairs (lower_user_id, higher_user_id, channel_id) \
             VALUES (1, 2, 21); \
             DELETE FROM users WHERE id = 2;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let guild_messages: Vec<(i64,)> =
            sqlx::query_as("SELECT id FROM messages WHERE channel_id = 20")
                .fetch_all(database.writer())
                .await
                .unwrap();
        let participants: Vec<(i64,)> =
            sqlx::query_as("SELECT user_id FROM direct_message_participants")
                .fetch_all(database.writer())
                .await
                .unwrap();
        let pairs: Vec<(i64,)> = sqlx::query_as("SELECT channel_id FROM direct_message_pairs")
            .fetch_all(database.writer())
            .await
            .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_CONVERSATIONS + 1))
        );
        assert_eq!(guild_messages, [(30,)]);
        assert_eq!(
            participants,
            [(1,)],
            "a deleted user leaves the conversation"
        );
        assert!(pairs.is_empty(), "the pair goes with either user");
    }

    #[tokio::test]
    async fn existing_guilds_and_channels_have_no_icon_and_theirs_go_with_them() {
        const LAST_VERSION_WITHOUT_ICONS: i64 = 13;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_ICONS, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0), (11, 'Other', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0), (21, 10, 'text', 'random', 1);",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let guilds: Vec<(Option<i64>, i64)> =
            sqlx::query_as("SELECT icon_id, icon_is_animated FROM guilds ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        let channels: Vec<(Option<i64>,)> =
            sqlx::query_as("SELECT icon_id FROM channels ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        sqlx::raw_sql(
            "INSERT INTO guild_images (id, guild_id, channel_id, still_id, size_bytes, \
             created_at_unix_milliseconds) VALUES (50, 10, NULL, 51, 9, 0), \
             (52, 10, 20, NULL, 9, 0), (53, 10, 21, NULL, 9, 0), (54, 11, NULL, NULL, 9, 0); \
             DELETE FROM channels WHERE id = 20; \
             DELETE FROM guilds WHERE id = 11;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let images: Vec<(i64,)> = sqlx::query_as("SELECT id FROM guild_images ORDER BY id")
            .fetch_all(database.writer())
            .await
            .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_ICONS + 1))
        );
        assert_eq!(guilds, [(None, 0), (None, 0)]);
        assert_eq!(channels, [(None,), (None,)]);
        assert_eq!(
            images,
            [(50,), (53,)],
            "icons go with their channel or guild"
        );
    }

    #[tokio::test]
    async fn existing_voice_channels_keep_the_default_bitrate_and_a_bitrate_stays_in_bounds() {
        const LAST_VERSION_WITHOUT_BITRATE: i64 = 46;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_BITRATE, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position, user_limit) \
             VALUES (20, 10, 'text', 'general', 0, NULL), (21, 10, 'voice', 'Lounge', 1, 5);",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let bitrates: Vec<(Option<i64>, Option<i64>)> =
            sqlx::query_as("SELECT bitrate, user_limit FROM channels ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        let in_bounds = sqlx::query("UPDATE channels SET bitrate = 128000 WHERE id = 21")
            .execute(database.writer())
            .await;
        let too_high = sqlx::query("UPDATE channels SET bitrate = 128001 WHERE id = 21")
            .execute(database.writer())
            .await;
        let too_low = sqlx::query("UPDATE channels SET bitrate = 23999 WHERE id = 21")
            .execute(database.writer())
            .await;
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_BITRATE + 1))
        );
        assert_eq!(
            bitrates,
            [(None, None), (None, Some(5))],
            "NULL is the default"
        );
        assert!(in_bounds.is_ok());
        assert!(too_high.is_err() && too_low.is_err());
    }

    #[tokio::test]
    async fn existing_users_have_no_profile_images_and_theirs_go_with_them() {
        const LAST_VERSION_WITHOUT_PROFILE_IMAGES: i64 = 10;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_PROFILE_IMAGES, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0);",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let before: Vec<(Option<i64>, i64, Option<i64>, i64)> = sqlx::query_as(
            "SELECT avatar_id, avatar_is_animated, banner_id, banner_is_animated FROM users",
        )
        .fetch_all(database.writer())
        .await
        .unwrap();
        sqlx::raw_sql(
            "INSERT INTO profile_images (id, user_id, still_id, size_bytes, \
             created_at_unix_milliseconds) VALUES (50, 1, 51, 9, 0), (52, 2, NULL, 9, 0); \
             UPDATE users SET avatar_id = 50, avatar_is_animated = 1 WHERE id = 1; \
             DELETE FROM users WHERE id = 1;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let images: Vec<(i64,)> = sqlx::query_as("SELECT id FROM profile_images")
            .fetch_all(database.writer())
            .await
            .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_PROFILE_IMAGES + 1))
        );
        assert_eq!(before, [(None, 0, None, 0), (None, 0, None, 0)]);
        assert_eq!(images, [(52,)], "a deleted account takes its pictures");
    }

    #[tokio::test]
    async fn attachments_go_with_their_message_and_keep_their_channel_messages() {
        const LAST_VERSION_WITHOUT_ATTACHMENTS: i64 = 9;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_ATTACHMENTS, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) \
             VALUES (30, 20, 1, 'hello'), (31, 20, 1, 'files');",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO attachments (id, channel_id, uploader_id, message_id, file_name, \
             content_type, size_bytes, created_at_unix_milliseconds) \
             VALUES (40, 20, 1, 31, 'a.png', 'image/png', 3, 0), \
             (41, 20, 1, NULL, 'b.txt', 'application/octet-stream', 3, 0); \
             DELETE FROM messages WHERE id = 31;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let attachments: Vec<(i64,)> = sqlx::query_as("SELECT id FROM attachments ORDER BY id")
            .fetch_all(database.writer())
            .await
            .unwrap();
        let messages: Vec<(i64,)> = sqlx::query_as("SELECT id FROM messages")
            .fetch_all(database.writer())
            .await
            .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_ATTACHMENTS + 1))
        );
        assert_eq!(
            attachments,
            [(41,)],
            "a deleted message takes its attachments"
        );
        assert_eq!(messages, [(30,)]);
    }

    #[tokio::test]
    async fn existing_everyone_roles_may_react_and_reactions_go_with_their_message() {
        const LAST_VERSION_WITHOUT_REACTIONS: i64 = 11;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_REACTIONS, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO roles (id, guild_id, name, permissions, position, color) \
             VALUES (10, 10, '@everyone', 1086, 0, 0), (11, 10, 'Muted', 0, 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0), (21, 10, 'text', 'announcements', 1); \
             INSERT INTO channel_permission_overwrites \
             (channel_id, target_id, target_kind, allow, deny) \
             VALUES (21, 10, 'role', 0, 4), (21, 11, 'role', 4, 0), (20, 1, 'member', 0, 6), \
             (20, 11, 'role', 0, 2); \
             INSERT INTO messages (id, channel_id, author_id, content) \
             VALUES (30, 20, 1, 'hello'), (31, 20, 1, 'again');",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let permissions: Vec<(i64, i64)> =
            sqlx::query_as("SELECT id, permissions FROM roles ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        let overwrites: Vec<(i64, i64, i64, i64)> = sqlx::query_as(
            "SELECT channel_id, target_id, allow, deny FROM channel_permission_overwrites \
             ORDER BY channel_id, target_id",
        )
        .fetch_all(database.writer())
        .await
        .unwrap();
        let pinned: Vec<(i64, Option<i64>)> =
            sqlx::query_as("SELECT id, pinned_at_unix_milliseconds FROM messages ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        sqlx::raw_sql(
            "INSERT INTO message_reactions (message_id, user_id, emoji) \
             VALUES (30, 1, '👍'), (31, 1, '👍'); \
             DELETE FROM messages WHERE id = 31;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let reactions: Vec<(i64,)> = sqlx::query_as("SELECT message_id FROM message_reactions")
            .fetch_all(database.writer())
            .await
            .unwrap();
        let duplicate = sqlx::query(
            "INSERT INTO message_reactions (message_id, user_id, emoji) VALUES (30, 1, '👍')",
        )
        .execute(database.writer())
        .await;
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_REACTIONS + 1))
        );
        assert_eq!(
            permissions,
            // Migrations 0022, 0023, 0033, 0038 and 0040 add CONNECT, SPEAK, USE_SOUNDBOARD, STREAM,
            // SEND_POLLS and SEND_CHECKLISTS to @everyone too.
            [
                (
                    10,
                    0x043e | 0x1_0000 | 0xC_0000 | 0x10_0000 | 0x20_0000 | 0x40_0000 | 0x80_0000
                ),
                (11, 0)
            ],
            "only @everyone gains ADD_REACTIONS"
        );
        assert_eq!(
            overwrites,
            [
                (20, 1, 0, 0x6 | 0x1_0000),
                (20, 11, 0, 0x2),
                (21, 10, 0, 0x4 | 0x1_0000),
                (21, 11, 0x4, 0),
            ],
            "channels closed to sending stay closed to new reactions"
        );
        assert_eq!(pinned, [(30, None), (31, None)]);
        assert_eq!(reactions, [(30,)], "a deleted message takes its reactions");
        assert!(duplicate.is_err(), "one reaction per user and emoji");
    }

    #[tokio::test]
    async fn a_group_goes_with_its_channel_and_its_owner_account_cannot_vanish_under_it() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let writer = database.writer();
        for statement in [
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'a', 'A', 'a@example.org', 'h', 0), \
             (2, 'b', 'B', 'b@example.org', 'h', 0)",
            "INSERT INTO channels (id, guild_id, kind, name, topic, parent_id, position) \
             VALUES (30, NULL, 'direct_message', 'Trip', '', NULL, 0)",
            "INSERT INTO group_conversations (channel_id, owner_id) VALUES (30, 1)",
            "INSERT INTO direct_message_participants (channel_id, user_id) VALUES (30, 1), (30, 2)",
        ] {
            sqlx::query(statement).execute(writer).await.unwrap();
        }
        let owner_deleted = sqlx::query("DELETE FROM users WHERE id = 1")
            .execute(writer)
            .await;
        sqlx::query("DELETE FROM channels WHERE id = 30")
            .execute(writer)
            .await
            .unwrap();
        let groups_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM group_conversations")
            .fetch_one(writer)
            .await
            .unwrap();
        database.close().await;

        assert!(
            owner_deleted.is_err(),
            "no account deletion path exists; one must hand groups over first"
        );
        assert_eq!(groups_left, 0);
    }

    #[tokio::test]
    async fn relationships_go_with_either_account_and_refuse_self_and_unknown_kinds() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let writer = database.writer();
        for statement in [
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'a', 'A', 'a@example.org', 'h', 0), \
             (2, 'b', 'B', 'b@example.org', 'h', 0), (3, 'c', 'C', 'c@example.org', 'h', 0)",
            "INSERT INTO relationships (user_id, other_user_id, kind, since_unix_milliseconds) \
             VALUES (1, 2, 'friend', 0), (2, 1, 'friend', 0), (3, 2, 'blocked', 0)",
        ] {
            sqlx::query(statement).execute(writer).await.unwrap();
        }
        let to_self = sqlx::query(
            "INSERT INTO relationships (user_id, other_user_id, kind, since_unix_milliseconds) \
             VALUES (1, 1, 'friend', 0)",
        )
        .execute(writer)
        .await;
        let unknown_kind = sqlx::query(
            "INSERT INTO relationships (user_id, other_user_id, kind, since_unix_milliseconds) \
             VALUES (1, 3, 'enemy', 0)",
        )
        .execute(writer)
        .await;
        sqlx::query("DELETE FROM users WHERE id = 2")
            .execute(writer)
            .await
            .unwrap();
        let remaining: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM relationships")
            .fetch_one(writer)
            .await
            .unwrap();
        database.close().await;

        assert!(to_self.is_err() && unknown_kind.is_err());
        assert_eq!(
            remaining, 0,
            "both sides and blocks of a deleted account go"
        );
    }

    #[tokio::test]
    async fn mentions_go_with_their_message_and_their_channel() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let writer = database.writer();
        for statement in [
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'owner', 'Owner', 'o@example.org', 'h', 0)",
            "INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Guild', 1, 0)",
            "INSERT INTO channels (id, guild_id, kind, name, topic, parent_id, position) \
             VALUES (20, 10, 'text', 'general', '', NULL, 0)",
            "INSERT INTO messages (id, channel_id, author_id, content) \
             VALUES (30, 20, 1, 'a'), (31, 20, 1, 'b')",
            "INSERT INTO message_mentions (user_id, channel_id, message_id) \
             VALUES (1, 20, 30), (1, 20, 31)",
        ] {
            sqlx::query(statement).execute(writer).await.unwrap();
        }
        let remaining = || async {
            sqlx::query_scalar::<_, i64>("SELECT message_id FROM message_mentions ORDER BY 1")
                .fetch_all(writer)
                .await
                .unwrap()
        };

        sqlx::query("DELETE FROM messages WHERE id = 30")
            .execute(writer)
            .await
            .unwrap();
        let after_message_deletion = remaining().await;
        sqlx::query("DELETE FROM channels WHERE id = 20")
            .execute(writer)
            .await
            .unwrap();
        let after_channel_deletion = remaining().await;
        database.close().await;

        assert_eq!(after_message_deletion, [31]);
        assert_eq!(after_channel_deletion, Vec::<i64>::new());
    }

    #[tokio::test]
    async fn every_change_to_who_sees_what_bumps_the_guild_permission_version() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let writer = database.writer();
        for statement in [
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'owner', 'Owner', 'o@example.org', 'h', 0), \
             (2, 'member', 'Member', 'm@example.org', 'h', 0), \
             (3, 'heir', 'Heir', 'h@example.org', 'h', 0)",
            "INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Guild', 1, 0), (20, 'Other guild', 1, 0)",
        ] {
            sqlx::query(statement).execute(writer).await.unwrap();
        }
        let version = || async {
            sqlx::query_scalar::<_, i64>("SELECT permission_version FROM guilds WHERE id = 10")
                .fetch_one(writer)
                .await
                .unwrap()
        };

        // Each statement must bump the version; the second list must not.
        let bumping = [
            "INSERT INTO guild_members (guild_id, user_id, joined_at_unix_milliseconds) \
             VALUES (10, 1, 0), (10, 2, 0), (10, 3, 0)",
            "INSERT INTO roles (id, guild_id, name, permissions, position) \
             VALUES (10, 10, '@everyone', 0, 0), (11, 10, 'Staff', 0, 1)",
            "INSERT INTO member_roles (guild_id, user_id, role_id) VALUES (10, 2, 11)",
            "UPDATE roles SET permissions = 1024 WHERE id = 11",
            "DELETE FROM member_roles WHERE user_id = 2",
            "INSERT INTO member_roles (guild_id, user_id, role_id) VALUES (10, 2, 11)",
            "DELETE FROM roles WHERE id = 11",
            "UPDATE guilds SET owner_id = 3 WHERE id = 10",
            "DELETE FROM guild_members WHERE guild_id = 10 AND user_id = 3",
            "DELETE FROM users WHERE id = 2",
        ];
        let mut bumped = Vec::new();
        for statement in bumping {
            let before = version().await;
            sqlx::query(statement).execute(writer).await.unwrap();
            bumped.push((statement, version().await > before));
        }
        let neutral = [
            "UPDATE guilds SET name = 'Renamed' WHERE id = 10",
            "INSERT INTO guild_members (guild_id, user_id, joined_at_unix_milliseconds) \
             VALUES (20, 1, 0)",
        ];
        let mut unchanged = Vec::new();
        for statement in neutral {
            let before = version().await;
            sqlx::query(statement).execute(writer).await.unwrap();
            unchanged.push((statement, version().await == before));
        }
        database.close().await;

        for (statement, did_bump) in bumped {
            assert!(did_bump, "no bump after: {statement}");
        }
        for (statement, did_not_bump) in unchanged {
            assert!(did_not_bump, "unexpected bump after: {statement}");
        }
    }

    #[tokio::test]
    async fn existing_users_are_online_without_custom_status_and_unknown_statuses_are_refused() {
        const LAST_VERSION_WITHOUT_PRESENCE: i64 = 16;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_PRESENCE, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'y', 0);",
        )
        .execute(database.writer())
        .await
        .unwrap();

        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let users: Vec<(i64, String, Option<String>)> =
            sqlx::query_as("SELECT id, presence_status, custom_status FROM users ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        let unknown_status = sqlx::query("UPDATE users SET presence_status = 'away' WHERE id = 1")
            .execute(database.writer())
            .await;
        database.close().await;

        assert_eq!(
            users,
            [
                (1, "online".to_owned(), None),
                (2, "online".to_owned(), None)
            ]
        );
        assert!(unknown_status.is_err());
    }

    #[tokio::test]
    async fn icons_and_reactions_stay_and_emoji_names_are_unique_per_guild_and_go_with_it() {
        const LAST_VERSION_WITHOUT_EMOJIS: i64 = 19;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_EMOJIS, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0), (11, 'Other', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) \
             VALUES (30, 20, 1, 'hello'); \
             INSERT INTO message_reactions (message_id, user_id, emoji) VALUES (30, 1, '👍'); \
             INSERT INTO guild_images (id, guild_id, channel_id, still_id, size_bytes, \
             created_at_unix_milliseconds) VALUES (50, 10, NULL, NULL, 9, 0); \
             UPDATE guilds SET icon_id = 50 WHERE id = 10;",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO guild_images (id, guild_id, channel_id, still_id, size_bytes, \
             created_at_unix_milliseconds) VALUES (60, 10, NULL, 61, 9, 0), \
             (62, 10, NULL, NULL, 9, 0), (63, 11, NULL, NULL, 9, 0), (64, 11, NULL, NULL, 9, 0); \
             INSERT INTO guild_emojis (id, guild_id, name) \
             VALUES (60, 10, 'party'), (62, 10, 'cake'), (63, 11, 'Party'), (64, 11, 'cake');",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let same_name_other_case =
            sqlx::query("UPDATE guild_emojis SET name = 'PARTY' WHERE id = 62")
                .execute(database.writer())
                .await;
        let without_picture =
            sqlx::query("INSERT INTO guild_emojis (id, guild_id, name) VALUES (70, 10, 'ghost')")
                .execute(database.writer())
                .await;
        sqlx::raw_sql("DELETE FROM guild_images WHERE id = 62; DELETE FROM guilds WHERE id = 11;")
            .execute(database.writer())
            .await
            .unwrap();
        let emojis: Vec<(i64, String)> =
            sqlx::query_as("SELECT id, name FROM guild_emojis ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        let kept: (Option<i64>, String) = sqlx::query_as(
            "SELECT guilds.icon_id, message_reactions.emoji FROM guilds, message_reactions \
             WHERE guilds.id = 10",
        )
        .fetch_one(database.writer())
        .await
        .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_EMOJIS + 1))
        );
        assert!(
            same_name_other_case.is_err(),
            "names are unique whatever the case"
        );
        assert!(without_picture.is_err(), "an emoji is a guild image");
        assert_eq!(
            emojis,
            [(60, "party".to_owned())],
            "emoji go with their picture or their guild"
        );
        assert_eq!(kept, (Some(50), "👍".to_owned()));
    }

    #[tokio::test]
    async fn existing_messages_are_indexed_for_search_and_later_writes_follow() {
        const LAST_VERSION_WITHOUT_SEARCH: i64 = 20;
        const REALISTIC_MESSAGE_COUNT: usize = 3_000;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_SEARCH, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0), (21, 10, 'text', 'random', 1); \
             INSERT INTO messages (id, channel_id, author_id, content, edited_at_unix_milliseconds, \
             pinned_at_unix_milliseconds) VALUES (5, 20, 1, 'Crème BRÛLÉE au café', 9, 9);",
        )
        .execute(database.writer())
        .await
        .unwrap();
        crate::storage::search::realistic_messages::insert_messages(
            database.writer(),
            100,
            REALISTIC_MESSAGE_COUNT,
            &[20, 21],
            &[1, 2],
        )
        .await;

        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let writer = database.writer();
        let matches = |expression: &'static str| async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM messages_fts WHERE messages_fts MATCH ?",
            )
            .bind(expression)
            .fetch_one(writer)
            .await
            .unwrap()
        };
        let unaccented = matches("creme AND brulee AND cafe").await;
        let indexed_rare_word = matches("xylophone").await;
        let stored_rare_word: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM messages WHERE ' ' || content || ' ' LIKE '% xylophone %'",
        )
        .fetch_one(writer)
        .await
        .unwrap();
        sqlx::raw_sql(
            "INSERT INTO messages (id, channel_id, author_id, content) VALUES (6, 20, 2, 'zebra'); \
             UPDATE messages SET content = 'okapi' WHERE id = 5; \
             UPDATE messages SET pinned_at_unix_milliseconds = NULL WHERE id = 6;",
        )
        .execute(writer)
        .await
        .unwrap();
        let after_writes = (
            matches("zebra").await,
            matches("okapi").await,
            matches("creme AND brulee AND cafe").await,
        );
        let integrity = sqlx::query(
            "INSERT INTO messages_fts (messages_fts, rank) VALUES ('integrity-check', 1)",
        )
        .execute(writer)
        .await;
        database.close().await;

        assert_eq!(unaccented, 1);
        assert!(indexed_rare_word > 0);
        assert_eq!(indexed_rare_word, stored_rare_word);
        assert_eq!(after_writes, (1, 1, 0));
        assert!(integrity.is_ok(), "{integrity:?}");
    }

    #[tokio::test]
    async fn the_latest_schema_keeps_the_search_index_in_step() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let triggers: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_schema WHERE type = 'trigger' AND tbl_name = 'messages' \
             AND name LIKE 'messages_fts_%' ORDER BY name",
        )
        .fetch_all(database.writer())
        .await
        .unwrap();
        let integrity = sqlx::query(
            "INSERT INTO messages_fts (messages_fts, rank) VALUES ('integrity-check', 1)",
        )
        .execute(database.writer())
        .await;
        database.close().await;

        assert_eq!(
            triggers,
            [
                "messages_fts_after_content_update",
                "messages_fts_after_delete",
                "messages_fts_after_insert"
            ]
        );
        assert!(integrity.is_ok(), "{integrity:?}");
    }

    #[tokio::test]
    async fn existing_everyone_roles_may_use_voice_and_channels_keep_no_user_limit() {
        const LAST_VERSION_WITHOUT_VOICE: i64 = 21;
        const CONNECT_AND_SPEAK: i64 = (1 << 18) | (1 << 19);
        // Migrations 0023, 0033, 0038 and 0040 add USE_SOUNDBOARD, STREAM, SEND_POLLS and
        // SEND_CHECKLISTS to @everyone too.
        const USE_SOUNDBOARD: i64 = (1 << 20) | (1 << 21) | (1 << 22) | (1 << 23);
        // VIEW_CHANNEL, SEND_MESSAGES, READ_MESSAGE_HISTORY, ATTACH_FILES, CREATE_INVITE,
        // CHANGE_NICKNAME and ADD_REACTIONS: the defaults before voice.
        const EVERYONE_BEFORE_VOICE: i64 = 0x1_241e;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_VOICE, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0), (50, 'Locked', 2, 0); \
             INSERT INTO roles (id, guild_id, name, permissions, position, color) \
             VALUES (10, 10, '@everyone', 74782, 0, 0), (11, 10, 'Muted', 0, 1, 0), \
             (50, 50, '@everyone', 0, 0, 0); \
             INSERT INTO guild_members (guild_id, user_id, joined_at_unix_milliseconds) \
             VALUES (10, 1, 0), (10, 2, 0), (50, 2, 0); \
             INSERT INTO channels (id, guild_id, kind, name, topic, position) \
             VALUES (20, 10, 'text', 'general', 'Hello', 0); \
             INSERT INTO channels (id, guild_id, kind, name, topic, position) \
             VALUES (21, 10, 'category', 'Talk', '', 1); \
             INSERT INTO messages (id, channel_id, author_id, content) \
             VALUES (30, 20, 1, 'hello');",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let permissions: Vec<(i64, i64)> =
            sqlx::query_as("SELECT id, permissions FROM roles ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        let channels: Vec<(i64, String, Option<i64>)> =
            sqlx::query_as("SELECT id, topic, user_limit FROM channels ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        let messages: Vec<(i64,)> = sqlx::query_as("SELECT id FROM messages")
            .fetch_all(database.writer())
            .await
            .unwrap();
        let voice_channel = sqlx::query(
            "INSERT INTO channels (id, guild_id, kind, name, topic, position, user_limit) \
             VALUES (22, 10, 'voice', 'Lounge', '', 2, 25)",
        )
        .execute(database.writer())
        .await;
        let out_of_range = sqlx::query(
            "INSERT INTO channels (id, guild_id, kind, name, topic, position, user_limit) \
             VALUES (23, 10, 'voice', 'Crowd', '', 3, 26)",
        )
        .execute(database.writer())
        .await;
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_VOICE + 1))
        );
        assert_eq!(
            permissions,
            [
                (
                    10,
                    EVERYONE_BEFORE_VOICE | CONNECT_AND_SPEAK | USE_SOUNDBOARD
                ),
                (11, 0),
                (50, CONNECT_AND_SPEAK | USE_SOUNDBOARD)
            ],
            "only @everyone roles gain CONNECT and SPEAK"
        );
        assert_eq!(
            channels,
            [(20, "Hello".to_owned(), None), (21, String::new(), None)]
        );
        assert_eq!(messages, [(30,)]);
        assert!(voice_channel.is_ok(), "{voice_channel:?}");
        assert!(out_of_range.is_err(), "user limits stop at 25");
    }

    #[tokio::test]
    async fn existing_everyone_roles_may_use_the_soundboard_and_deleted_sounds_clear_join_sounds() {
        const LAST_VERSION_WITHOUT_SOUNDS: i64 = 22;
        const USE_SOUNDBOARD: i64 = 1 << 20;
        // Migrations 0033, 0038 and 0040 add STREAM, SEND_POLLS and SEND_CHECKLISTS to @everyone too.
        const STREAM: i64 = (1 << 21) | (1 << 22) | (1 << 23);
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_SOUNDS, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO roles (id, guild_id, name, permissions, position, color) \
             VALUES (10, 10, '@everyone', 860190, 0, 0), (11, 10, 'Muted', 0, 1, 0); \
             INSERT INTO guild_members (guild_id, user_id, joined_at_unix_milliseconds) \
             VALUES (10, 1, 5), (10, 2, 6);",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let permissions: Vec<(i64, i64)> =
            sqlx::query_as("SELECT id, permissions FROM roles ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        sqlx::raw_sql(
            "INSERT INTO guild_sounds (id, guild_id, name, emoji, duration_milliseconds, \
             size_bytes, created_at_unix_milliseconds) VALUES (40, 10, 'Horn', NULL, 5200, 499244, 0); \
             UPDATE guild_members SET join_sound_id = 40 WHERE user_id = 2;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let too_long = sqlx::query(
            "INSERT INTO guild_sounds (id, guild_id, name, emoji, duration_milliseconds, \
             size_bytes, created_at_unix_milliseconds) VALUES (41, 10, 'Long', NULL, 5201, 1, 0)",
        )
        .execute(database.writer())
        .await;
        sqlx::query("DELETE FROM guild_sounds WHERE id = 40")
            .execute(database.writer())
            .await
            .unwrap();
        let members: Vec<(i64, i64, Option<i64>)> = sqlx::query_as(
            "SELECT user_id, joined_at_unix_milliseconds, join_sound_id FROM guild_members \
             ORDER BY user_id",
        )
        .fetch_all(database.writer())
        .await
        .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_SOUNDS + 1))
        );
        assert_eq!(
            permissions,
            [(10, 0xD_201E | USE_SOUNDBOARD | STREAM), (11, 0)],
            "only @everyone gains USE_SOUNDBOARD"
        );
        assert!(too_long.is_err(), "sounds last 5.2 s at most");
        assert_eq!(
            members,
            [(1, 5, None), (2, 6, None)],
            "members keep their rows and lose a deleted join sound"
        );
    }

    #[tokio::test]
    async fn existing_roles_are_not_displayed_separately_and_only_booleans_are_kept() {
        const LAST_VERSION_WITHOUT_DISPLAYED_ROLES: i64 = 31;
        // Migrations 0033, 0038 and 0040 add STREAM, SEND_POLLS and SEND_CHECKLISTS to @everyone.
        const STREAM: i64 = (1 << 21) | (1 << 22) | (1 << 23);
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_DISPLAYED_ROLES, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO roles (id, guild_id, name, permissions, position, color) \
             VALUES (10, 10, '@everyone', 6, 0, 0), (11, 10, 'Moderators', 8, 1, 255);",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let version_before: i64 =
            sqlx::query_scalar("SELECT permission_version FROM guilds WHERE id = 10")
                .fetch_one(database.writer())
                .await
                .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let roles: Vec<(i64, String, i64, i64, i64, i64)> = sqlx::query_as(
            "SELECT id, name, permissions, position, color, is_displayed_separately FROM roles \
             ORDER BY id",
        )
        .fetch_all(database.writer())
        .await
        .unwrap();
        let not_a_boolean =
            sqlx::query("UPDATE roles SET is_displayed_separately = 2 WHERE id = 11")
                .execute(database.writer())
                .await;
        sqlx::query("UPDATE roles SET is_displayed_separately = 1 WHERE id = 11")
            .execute(database.writer())
            .await
            .unwrap();
        let version_after: i64 =
            sqlx::query_scalar("SELECT permission_version FROM guilds WHERE id = 10")
                .fetch_one(database.writer())
                .await
                .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_DISPLAYED_ROLES + 1))
        );
        assert_eq!(
            roles,
            [
                (10, "@everyone".to_owned(), 6 | STREAM, 0, 0, 0),
                (11, "Moderators".to_owned(), 8, 1, 255, 0)
            ],
            "roles keep every field and start not displayed separately"
        );
        assert!(not_a_boolean.is_err(), "only 0 and 1 are stored");
        assert!(
            version_after > version_before,
            "displaying a role separately refreshes cached permission snapshots"
        );
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)] // One scenario: migrate, store, cascade, count, plan.
    async fn existing_roles_are_not_mentionable_and_role_mentions_are_counted_by_index() {
        const LAST_VERSION_WITHOUT_ROLE_MENTIONS: i64 = 34;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_ROLE_MENTIONS, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO roles (id, guild_id, name, permissions, position, color) \
             VALUES (10, 10, '@everyone', 6, 0, 0), (11, 10, 'Moderators', 8, 1, 255); \
             INSERT INTO guild_members (guild_id, user_id, joined_at_unix_milliseconds) \
             VALUES (10, 1, 0), (10, 2, 0); \
             INSERT INTO member_roles (guild_id, user_id, role_id) VALUES (10, 2, 11); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) \
             VALUES (30, 20, 1, 'hi'), (31, 20, 1, 'again');",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let roles: Vec<(i64, String, i64)> =
            sqlx::query_as("SELECT id, name, is_mentionable FROM roles ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        let not_a_boolean = sqlx::query("UPDATE roles SET is_mentionable = 2 WHERE id = 11")
            .execute(database.writer())
            .await;
        sqlx::raw_sql(
            "INSERT INTO message_role_mentions (role_id, channel_id, message_id) \
             VALUES (11, 20, 30), (10, 20, 30), (10, 20, 31); \
             DELETE FROM messages WHERE id = 31;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let remaining: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT role_id, message_id FROM message_role_mentions ORDER BY role_id",
        )
        .fetch_all(database.writer())
        .await
        .unwrap();
        let counts = messages::unread_mention_counts(
            &database,
            Snowflake::from_raw(2),
            &[Snowflake::from_raw(20)],
            100,
        )
        .await
        .unwrap();
        let author_counts = messages::unread_mention_counts(
            &database,
            Snowflake::from_raw(1),
            &[Snowflake::from_raw(20)],
            100,
        )
        .await
        .unwrap();
        let plan_query = format!(
            "EXPLAIN QUERY PLAN {}",
            messages::UNREAD_MENTION_COUNTS_QUERY
        );
        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(plan_query))
            .bind(2_i64)
            .bind("[20]")
            .bind(100_i64)
            .fetch_all(database.writer())
            .await
            .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_ROLE_MENTIONS + 1))
        );
        assert_eq!(
            roles,
            [
                (10, "@everyone".to_owned(), 0),
                (11, "Moderators".to_owned(), 0)
            ]
        );
        assert!(not_a_boolean.is_err(), "only 0 and 1 are stored");
        assert_eq!(
            remaining,
            [(10, 30), (11, 30)],
            "rows go with their message"
        );
        assert_eq!(
            counts,
            [(Snowflake::from_raw(20), 1)],
            "two roles, one message"
        );
        assert_eq!(author_counts, [(Snowflake::from_raw(20), 0)]);
        let plan = plan
            .into_iter()
            .map(|row| row.3)
            .collect::<Vec<_>>()
            .join("\n");
        for table in ["message_role_mentions", "message_mentions", "member_roles"] {
            assert!(
                !plan.contains(&format!("SCAN {table}")),
                "{table} is searched, not scanned:\n{plan}"
            );
        }
        assert!(
            plan.contains(
                "SEARCH message_role_mentions USING PRIMARY KEY \
                 (channel_id=? AND role_id=? AND message_id>?)"
            ),
            "only unread mentions of the reader's roles are read:\n{plan}"
        );
    }

    #[tokio::test]
    async fn existing_everyone_roles_may_turn_their_camera_on_and_create_polls_and_checklists() {
        const LAST_VERSION_WITHOUT_VIDEO: i64 = 32;
        const STREAM: i64 = 1 << 21;
        // Migration 0040 grants SEND_CHECKLISTS the same way (ADR-0047).
        const SEND_POLLS: i64 = (1 << 22) | (1 << 23);
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_WITHOUT_VIDEO, database.writer())
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0), (50, 'Locked', 1, 0); \
             INSERT INTO roles (id, guild_id, name, permissions, position, color) \
             VALUES (10, 10, '@everyone', 1974302, 0, 0), (11, 10, 'Muted', 0, 1, 0), \
             (50, 50, '@everyone', 0, 0, 0);",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let version_before: i64 =
            sqlx::query_scalar("SELECT permission_version FROM guilds WHERE id = 10")
                .fetch_one(database.writer())
                .await
                .unwrap();

        let outcome = migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let permissions: Vec<(i64, i64)> =
            sqlx::query_as("SELECT id, permissions FROM roles ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        let version_after: i64 =
            sqlx::query_scalar("SELECT permission_version FROM guilds WHERE id = 10")
                .fetch_one(database.writer())
                .await
                .unwrap();
        database.close().await;

        assert_eq!(
            outcome.applied_versions.first(),
            Some(&(LAST_VERSION_WITHOUT_VIDEO + 1))
        );
        // Migration 0038 grants SEND_POLLS the same way (ADR-0043).
        assert_eq!(
            permissions,
            [
                (10, 0x1E_201E | STREAM | SEND_POLLS),
                (11, 0),
                (50, STREAM | SEND_POLLS)
            ],
            "only @everyone roles gain STREAM, SEND_POLLS and SEND_CHECKLISTS"
        );
        assert!(
            version_after > version_before,
            "granting STREAM refreshes cached permission snapshots"
        );
    }

    #[tokio::test]
    async fn polls_and_their_votes_go_with_their_message_and_votes_with_their_voter() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) \
             VALUES (30, 20, 1, ''), (31, 20, 1, ''); \
             INSERT INTO polls (message_id, question, allows_multiple_answers, \
             expires_at_unix_milliseconds) VALUES (30, 'q', 0, 9), (31, 'q', 1, 9); \
             INSERT INTO poll_answers (message_id, answer_id, text) \
             VALUES (30, 1, 'a'), (30, 2, 'b'), (31, 1, 'a'); \
             INSERT INTO poll_votes (message_id, answer_id, user_id) \
             VALUES (30, 1, 1), (30, 2, 2), (31, 1, 2); \
             DELETE FROM messages WHERE id = 30; \
             DELETE FROM users WHERE id = 2;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let polls: Vec<i64> = sqlx::query_scalar("SELECT message_id FROM polls")
            .fetch_all(database.writer())
            .await
            .unwrap();
        let answers: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM poll_answers")
            .fetch_one(database.writer())
            .await
            .unwrap();
        let votes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM poll_votes")
            .fetch_one(database.writer())
            .await
            .unwrap();
        let out_of_range = sqlx::query(
            "INSERT INTO poll_answers (message_id, answer_id, text) VALUES (31, 11, 'x')",
        )
        .execute(database.writer())
        .await;
        database.close().await;

        assert_eq!(polls, [31]);
        assert_eq!(answers, 1);
        assert_eq!(votes, 0, "the deleted poll's and the deleted voter's");
        assert!(out_of_range.is_err(), "at most 10 answers");
    }

    #[tokio::test]
    async fn checklists_and_progress_bars_go_with_their_message_and_refuse_bad_rows() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) \
             VALUES (30, 20, 1, ''), (31, 20, 1, ''), (32, 20, 1, ''); \
             INSERT INTO checklists (message_id, title, revision, next_item_id) \
             VALUES (30, 'Release', 1, 3), (31, 'Chores', 0, 2); \
             INSERT INTO checklist_items (message_id, item_id, text, checked_by_user_id, \
             checked_at_unix_milliseconds) VALUES (30, 1, 'Tag', 1, 5), (30, 2, 'Deploy', NULL, NULL), \
             (31, 1, 'Dishes', NULL, NULL); \
             INSERT INTO progress_bars (message_id, label, value, maximum, revision) \
             VALUES (30, 'Sync', 3, 5, 0), (32, 'Migration', 1, 2, 0); \
             DELETE FROM messages WHERE id = 30;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let checklists: Vec<i64> = sqlx::query_scalar("SELECT message_id FROM checklists")
            .fetch_all(database.writer())
            .await
            .unwrap();
        let items: Vec<i64> = sqlx::query_scalar("SELECT message_id FROM checklist_items")
            .fetch_all(database.writer())
            .await
            .unwrap();
        let bars: Vec<i64> = sqlx::query_scalar("SELECT message_id FROM progress_bars")
            .fetch_all(database.writer())
            .await
            .unwrap();
        let above_maximum = sqlx::query("UPDATE progress_bars SET value = 3 WHERE message_id = 32")
            .execute(database.writer())
            .await;
        let half_tick =
            sqlx::query("UPDATE checklist_items SET checked_by_user_id = 1 WHERE message_id = 31")
                .execute(database.writer())
                .await;
        database.close().await;

        assert_eq!(checklists, [31]);
        assert_eq!(items, [31]);
        assert_eq!(bars, [32]);
        assert!(above_maximum.is_err(), "a value is at most the maximum");
        assert!(half_tick.is_err(), "who ticked and when go together");
    }

    #[tokio::test]
    async fn role_menus_go_with_their_message_and_options_and_join_roles_with_their_role() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \n             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \n             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \n             VALUES (10, 'Club', 1, 0); \n             INSERT INTO roles (id, guild_id, name, permissions, position) \n             VALUES (10, 10, '@everyone', 0, 0), (11, 10, 'Blue', 0, 1), (12, 10, 'Red', 0, 2); \n             INSERT INTO channels (id, guild_id, kind, name, position) \n             VALUES (20, 10, 'text', 'general', 0); \n             INSERT INTO messages (id, channel_id, author_id, content) \n             VALUES (30, 20, 1, ''), (31, 20, 1, ''); \n             INSERT INTO role_menus (message_id, title, description, mode, is_closed, \n             granter_user_id, revision) VALUES (30, 'Colours', '', 0, 0, 1, 0), \n             (31, 'Rules', 'Read them', 2, 1, 1, 3); \n             INSERT INTO role_menu_options (message_id, role_id, position, label, emoji) \n             VALUES (30, 11, 0, 'Blue', NULL), (31, 11, 0, 'Blue', '🔵'), (31, 12, 1, 'Red', NULL); \n             INSERT INTO guild_join_roles (guild_id, role_id, granter_user_id) \n             VALUES (10, 11, 1), (10, 12, 1); \n             DELETE FROM messages WHERE id = 30; \n             DELETE FROM roles WHERE id = 12;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let menus: Vec<i64> = sqlx::query_scalar("SELECT message_id FROM role_menus")
            .fetch_all(database.writer())
            .await
            .unwrap();
        let options: Vec<(i64, i64)> =
            sqlx::query_as("SELECT message_id, role_id FROM role_menu_options")
                .fetch_all(database.writer())
                .await
                .unwrap();
        let join_roles: Vec<i64> = sqlx::query_scalar("SELECT role_id FROM guild_join_roles")
            .fetch_all(database.writer())
            .await
            .unwrap();
        let unknown_mode = sqlx::query("UPDATE role_menus SET mode = 3 WHERE message_id = 31")
            .execute(database.writer())
            .await;
        let twenty_first = sqlx::query(
            "INSERT INTO role_menu_options (message_id, role_id, position, label) \n             VALUES (31, 10, 20, 'x')",
        )
        .execute(database.writer())
        .await;
        database.close().await;

        assert_eq!(menus, [31]);
        assert_eq!(
            options,
            [(31, 11)],
            "the deleted message's and the deleted role's"
        );
        assert_eq!(join_roles, [11]);
        assert!(unknown_mode.is_err(), "three modes");
        assert!(twenty_first.is_err(), "at most 20 options");
    }

    #[tokio::test]
    async fn sites_recorded_without_an_icon_are_asked_again_and_others_keep_their_date() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR.run_to(44, database.writer()).await.unwrap();
        sqlx::raw_sql(
            "INSERT INTO profile_link_icons (host, file_id, size_bytes,              refresh_after_unix_milliseconds) VALUES ('github.com', NULL, NULL, 9000),              ('example.org', 77, 120, 9000);",
        )
        .execute(database.writer())
        .await
        .unwrap();
        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let refreshes: Vec<(String, i64)> = sqlx::query_as(
            "SELECT host, refresh_after_unix_milliseconds FROM profile_link_icons ORDER BY host",
        )
        .fetch_all(database.writer())
        .await
        .unwrap();
        database.close().await;

        assert_eq!(
            refreshes,
            [
                ("example.org".to_owned(), 9000),
                ("github.com".to_owned(), 0)
            ]
        );
    }

    #[tokio::test]
    async fn call_records_go_with_their_message_and_unfinished_ones_end_at_start() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        // The last migration before call messages (0044), with a conversation and its history.
        MIGRATOR.run_to(43, database.writer()).await.unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0), (3, 'cy', 'Cy', 'cy@example.org', 'x', 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (21, NULL, 'direct_message', '', 0); \
             INSERT INTO direct_message_participants (channel_id, user_id) VALUES (21, 1), (21, 2); \
             INSERT INTO direct_message_pairs (lower_user_id, higher_user_id, channel_id) \
             VALUES (1, 2, 21); \
             INSERT INTO messages (id, channel_id, author_id, content) \
             VALUES (30, 21, 1, 'hi'), (31, 21, 2, 'hello');",
        )
        .execute(database.writer())
        .await
        .unwrap();
        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let older_messages_are_calls: i64 =
            sqlx::query_scalar("SELECT count(*) FROM call_messages")
                .fetch_one(database.writer())
                .await
                .unwrap();
        sqlx::raw_sql(
            "INSERT INTO messages (id, channel_id, author_id, content) \
             VALUES (32, 21, 1, ''), (33, 21, 2, ''), (34, 21, 1, ''); \
             INSERT INTO call_messages (message_id, ended_at_unix_milliseconds) \
             VALUES (32, 500), (33, NULL), (34, NULL); \
             INSERT INTO call_message_participants (message_id, user_id) \
             VALUES (32, 1), (32, 2), (32, 3), (34, 1); \
             DELETE FROM users WHERE id = 3; \
             DELETE FROM messages WHERE id = 34;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let ended = crate::storage::call_messages::end_unfinished_calls(&database, 9_000)
            .await
            .unwrap();
        let records = crate::storage::call_messages::calls_of_messages(
            &database,
            &[
                Snowflake::from_raw(30),
                Snowflake::from_raw(32),
                Snowflake::from_raw(33),
                Snowflake::from_raw(34),
            ],
        )
        .await
        .unwrap();
        let participants_left: i64 =
            sqlx::query_scalar("SELECT count(*) FROM call_message_participants")
                .fetch_one(database.writer())
                .await
                .unwrap();
        let negative_end = sqlx::query(
            "UPDATE call_messages SET ended_at_unix_milliseconds = -1 WHERE message_id = 32",
        )
        .execute(database.writer())
        .await;
        database.close().await;

        assert_eq!(older_messages_are_calls, 0);
        assert_eq!(ended, 1, "only the unfinished call left");
        assert_eq!(records.len(), 2, "{records:?}");
        assert_eq!(
            records[&Snowflake::from_raw(32)],
            MessageCall {
                participant_ids: vec![Snowflake::from_raw(1), Snowflake::from_raw(2)],
                ended_at_unix_milliseconds: Some(500),
            },
            "a deleted account leaves the record"
        );
        assert_eq!(
            records[&Snowflake::from_raw(33)].ended_at_unix_milliseconds,
            Some(9_000)
        );
        assert_eq!(
            participants_left, 2,
            "deleted with their message or account"
        );
        assert!(negative_end.is_err());
    }

    #[tokio::test]
    async fn existing_roles_have_no_icon_and_profiles_go_with_their_user() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        // The last migration before role icons and profile links (0043).
        MIGRATOR.run_to(40, database.writer()).await.unwrap();
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 2, 0); \
             INSERT INTO roles (id, guild_id, name, color, permissions, position) \
             VALUES (10, 10, '@everyone', 0, 0, 0), (11, 10, 'Helpers', 0, 0, 1);",
        )
        .execute(database.writer())
        .await
        .unwrap();
        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let icons: Vec<(Option<i64>, i64, Option<String>)> = sqlx::query_as(
            "SELECT icon_id, icon_is_animated, unicode_emoji FROM roles ORDER BY id",
        )
        .fetch_all(database.writer())
        .await
        .unwrap();
        let both = sqlx::query("UPDATE roles SET icon_id = 5, unicode_emoji = 'x' WHERE id = 11")
            .execute(database.writer())
            .await;
        sqlx::raw_sql(
            "INSERT INTO user_profiles (user_id, about_me) VALUES (1, 'Hi'), (2, 'Yo'); \
             INSERT INTO user_profile_links (user_id, position, url, label, host) \
             VALUES (1, 0, 'https://a.example/', NULL, 'a.example'), \
             (2, 4, 'https://b.example/', 'B', 'b.example'); \
             INSERT INTO profile_link_icons (host, file_id, size_bytes, \
             refresh_after_unix_milliseconds) VALUES ('a.example', 7, 100, 0), \
             ('b.example', NULL, NULL, 0); \
             DELETE FROM users WHERE id = 1;",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let profiles: Vec<i64> = sqlx::query_scalar("SELECT user_id FROM user_profiles")
            .fetch_all(database.writer())
            .await
            .unwrap();
        let links: Vec<i64> = sqlx::query_scalar("SELECT user_id FROM user_profile_links")
            .fetch_all(database.writer())
            .await
            .unwrap();
        let sixth_link = sqlx::query(
            "INSERT INTO user_profile_links (user_id, position, url, host) \
             VALUES (2, 5, 'https://c.example/', 'c.example')",
        )
        .execute(database.writer())
        .await;
        let file_without_size =
            sqlx::query("UPDATE profile_link_icons SET file_id = 8 WHERE host = 'b.example'")
                .execute(database.writer())
                .await;
        database.close().await;

        assert_eq!(icons, [(None, 0, None), (None, 0, None)]);
        assert!(both.is_err(), "a picture or an emoji, never both");
        assert_eq!(profiles, [2]);
        assert_eq!(links, [2]);
        assert!(sixth_link.is_err(), "five links at most");
        assert!(
            file_without_size.is_err(),
            "a file and its size go together"
        );
    }

    #[tokio::test]
    async fn previews_stored_before_provider_embeds_keep_their_card_and_have_no_embed() {
        const LAST_VERSION_BEFORE_EMBEDS: i64 = 38;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_BEFORE_EMBEDS, database.writer())
            .await
            .unwrap();
        // A YouTube card with its picture, a text-only card, and an empty fetch, as 0036 stored.
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) VALUES (30, 20, 1, \
             'https://youtu.be/dQw4w9WgXcQ https://example.org/ https://gone.example/'); \
             INSERT INTO link_previews (id, url_sha256, url, title, description, site_name, \
             theme_color, image_file_id, image_content_type, image_size_bytes, image_width, \
             image_height, is_empty, fetched_at_unix_milliseconds, expires_at_unix_milliseconds) \
             VALUES (40, randomblob(32), 'https://www.youtube.com/watch?v=dQw4w9WgXcQ', \
             'Never Gonna Give You Up', 'The official video', 'YouTube', 16711680, 400, \
             'image/avif', 18000, 1280, 720, 0, 1, 86400001), \
             (41, randomblob(32), 'https://example.org/', 'Example', NULL, NULL, NULL, NULL, \
             NULL, NULL, NULL, NULL, 0, 1, 86400001), \
             (42, randomblob(32), 'https://gone.example/', NULL, NULL, NULL, NULL, NULL, NULL, \
             NULL, NULL, NULL, 1, 1, 3600001); \
             INSERT INTO message_link_previews (message_id, position, link_preview_id) \
             VALUES (30, 0, 40), (30, 1, 41);",
        )
        .execute(database.writer())
        .await
        .unwrap();

        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let message = Snowflake::from_raw(30);
        let shown = crate::storage::link_previews::previews_of_messages(&database, &[message])
            .await
            .unwrap();
        let embeds: Vec<Option<String>> =
            sqlx::query_scalar("SELECT embed FROM link_previews ORDER BY id")
                .fetch_all(database.writer())
                .await
                .unwrap();
        let invalid = sqlx::query("UPDATE link_previews SET embed = 'not json' WHERE id = 41")
            .execute(database.writer())
            .await;
        database.close().await;

        let shown = &shown[&message];
        assert_eq!(shown.len(), 2);
        let youtube = &shown[0];
        assert_eq!(youtube.title.as_deref(), Some("Never Gonna Give You Up"));
        assert_eq!(youtube.theme_color, Some(0x00ff_0000));
        assert_eq!(youtube.image.as_ref().map(|image| image.width), Some(1280));
        assert_eq!(shown[1].url, "https://example.org/");
        assert!(shown.iter().all(|preview| preview.embed.is_none()));
        assert_eq!(embeds, [None, None, None]);
        assert!(invalid.is_err(), "the column only holds JSON");
    }

    #[tokio::test]
    async fn previews_stored_before_site_icons_keep_their_card_and_have_no_icon() {
        const LAST_VERSION_BEFORE_ICONS: i64 = 45;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_BEFORE_ICONS, database.writer())
            .await
            .unwrap();
        // A YouTube card with its picture and embed, a page card, and an empty fetch no message
        // shows, as 0036 and 0039 stored them.
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 1, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO messages (id, channel_id, author_id, content) VALUES (30, 20, 1, \
             'https://youtu.be/dQw4w9WgXcQ https://example.org/'); \
             INSERT INTO link_previews (id, url_sha256, url, title, description, site_name, \
             theme_color, image_file_id, image_content_type, image_size_bytes, image_width, \
             image_height, is_empty, fetched_at_unix_milliseconds, expires_at_unix_milliseconds, \
             embed) \
             VALUES (40, randomblob(32), 'https://www.youtube.com/watch?v=dQw4w9WgXcQ', \
             'Never Gonna Give You Up', NULL, 'YouTube', 16711680, 400, 'image/avif', 18000, \
             1280, 720, 0, 1, 86400001, \
             '{\"kind\":\"youtube_video\",\"video_id\":\"dQw4w9WgXcQ\"}'), \
             (41, randomblob(32), 'https://example.org/', 'Example', 'A page', NULL, NULL, NULL, \
             NULL, NULL, NULL, NULL, 0, 1, 86400001, NULL), \
             (42, randomblob(32), 'https://gone.example/', NULL, NULL, NULL, NULL, NULL, NULL, \
             NULL, NULL, NULL, 1, 1, 3600001, NULL); \
             INSERT INTO message_link_previews (message_id, position, link_preview_id) \
             VALUES (30, 0, 40), (30, 1, 41);",
        )
        .execute(database.writer())
        .await
        .unwrap();

        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let message = Snowflake::from_raw(30);
        let shown = crate::storage::link_previews::previews_of_messages(&database, &[message])
            .await
            .unwrap();
        let files = crate::storage::link_previews::all_preview_image_file_ids(&database)
            .await
            .unwrap();
        let icon = sqlx::query(
            "UPDATE link_previews SET icon_file_id = 410, icon_content_type = 'image/webp', \
             icon_size_bytes = 300 WHERE id = 41",
        )
        .execute(database.writer())
        .await;
        let with_icon = crate::storage::link_previews::previews_of_messages(&database, &[message])
            .await
            .unwrap();
        let files_with_icon = crate::storage::link_previews::all_preview_image_file_ids(&database)
            .await
            .unwrap();
        let file_without_size =
            sqlx::query("UPDATE link_previews SET icon_file_id = 420 WHERE id = 42")
                .execute(database.writer())
                .await;
        let negative_size = sqlx::query(
            "UPDATE link_previews SET icon_file_id = 420, icon_content_type = 'image/webp', \
             icon_size_bytes = -1 WHERE id = 42",
        )
        .execute(database.writer())
        .await;
        database.close().await;

        let shown = &shown[&message];
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[0].image.as_ref().map(|image| image.width), Some(1280));
        assert!(shown[0].embed.is_some());
        assert_eq!(shown[1].title.as_deref(), Some("Example"));
        assert!(shown.iter().all(|preview| !preview.has_icon));
        assert_eq!(files, [Snowflake::from_raw(400)]);
        assert!(icon.is_ok());
        assert!(with_icon[&message][1].has_icon);
        assert_eq!(
            files_with_icon,
            [Snowflake::from_raw(400), Snowflake::from_raw(410)],
            "the orphan sweep keeps an icon its preview holds"
        );
        assert!(
            file_without_size.is_err(),
            "a file, its type and its size go together"
        );
        assert!(negative_size.is_err());
    }

    /// The owner's instance shape: a few dozen accounts, accented names, names shared in another
    /// case or accent, emoji, a disabled account, an old username that is the reserved word.
    #[tokio::test]
    #[allow(clippy::too_many_lines)] // The accounts and what each becomes, side by side.
    async fn older_accounts_keep_their_name_when_free_oldest_first_and_all_get_a_friend_code() {
        const LAST_VERSION_BEFORE_UNIQUE_NAMES: i64 = 40;
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        MIGRATOR
            .run_to(LAST_VERSION_BEFORE_UNIQUE_NAMES, database.writer())
            .await
            .unwrap();
        // (id, created at, username, display name, name expected after the migration)
        let mut accounts: Vec<(i64, i64, String, String, String)> = [
            (1, 100, "paul", "Paul Carouge", "Paul Carouge"),
            (2, 200, "elodie", "Élodie", "Élodie 2"),
            (3, 150, "elo", "elodie", "elodie"),
            (4, 300, "aurore", "Aurore 🌸", "Aurore"),
            (5, 310, "aurore.b", "aurore", "aurore 2"),
            (6, 320, "flower", "🌸🌸", "flower"),
            (7, 330, "flower2", "flower", "flower 2"),
            (8, 340, "twin.a", "Twin", "Twin"),
            (9, 340, "twin.b", "TWIN", "TWIN 2"),
            (10, 340, "twin.c", "twïn", "twïn 3"),
            (11, 350, "everyone", "Everyone", "everyone 1"),
            (12, 360, "ghost", "Paul Carouge", "Paul Carouge 2"),
            (13, 370, "jp", "Jean-Paul (admin)", "Jean-Paul admin"),
            (
                14,
                380,
                "long",
                "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdef",
                "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdef",
            ),
            (
                15,
                390,
                "long2",
                "abcdefghijklmnopqrstuvwxyzabcdef",
                "abcdefghijklmnopqrstuvwxyzabcd 2",
            ),
        ]
        .into_iter()
        .map(|(id, created_at, username, display_name, expected)| {
            (
                id,
                created_at,
                username.into(),
                display_name.into(),
                expected.into(),
            )
        })
        .collect();
        for number in 16..=40 {
            accounts.push((
                number,
                400 + number,
                format!("member{number}"),
                format!("Membre {number}"),
                format!("Membre {number}"),
            ));
        }
        for (id, created_at, username, display_name, _) in &accounts {
            sqlx::query(
                "INSERT INTO users (id, username, display_name, email, password_hash, \
                 created_at_unix_milliseconds) VALUES (?, ?, ?, ?, 'x', ?)",
            )
            .bind(id)
            .bind(username)
            .bind(display_name)
            .bind(format!("{username}@example.org"))
            .bind(created_at)
            .execute(database.writer())
            .await
            .unwrap();
        }
        sqlx::query("UPDATE users SET disabled_at_unix_milliseconds = 1 WHERE id = 12")
            .execute(database.writer())
            .await
            .unwrap();

        migrate_with_backup(&database, &directory.path().join("backups"))
            .await
            .unwrap();
        let read_rows = || async {
            sqlx::query_as::<_, (i64, String, String, String, i64)>(
                "SELECT id, username, display_name, name_key, friend_code FROM users ORDER BY id",
            )
            .fetch_all(database.writer())
            .await
            .unwrap()
        };
        let rows = read_rows().await;
        let given_again =
            crate::storage::account_names::give_names_and_friend_codes_to_older_accounts(&database)
                .await
                .unwrap();
        let rows_after_a_restart = read_rows().await;
        let found_by_folded_name = crate::storage::accounts::find_user_by_login(
            &database,
            &crate::domain::account_names::account_name_key("ÉLODIE"),
            "ÉLODIE",
        )
        .await
        .unwrap()
        .map(|user| user.id.raw());
        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(
            "EXPLAIN QUERY PLAN SELECT id FROM users WHERE name_key = 'x' OR email = 'x'",
        )
        .fetch_all(database.writer())
        .await
        .unwrap();
        let plan: Vec<String> = plan.into_iter().map(|row| row.3).collect();
        database.close().await;

        assert_eq!(rows.len(), accounts.len());
        for ((id, username, display_name, name_key, friend_code), account) in
            rows.iter().zip(&accounts)
        {
            assert_eq!(*id, account.0);
            assert_eq!(display_name, &account.4, "account {id}");
            assert_eq!(username, display_name, "the deprecated username follows");
            assert_eq!(
                name_key,
                &crate::domain::account_names::account_name_key(display_name)
            );
            assert!((0..1_i64 << 40).contains(friend_code));
        }
        let keys: std::collections::HashSet<_> = rows.iter().map(|row| &row.3).collect();
        let codes: std::collections::HashSet<_> = rows.iter().map(|row| row.4).collect();
        assert_eq!((keys.len(), codes.len()), (rows.len(), rows.len()));
        assert_eq!(given_again, 0);
        assert_eq!(
            rows_after_a_restart, rows,
            "names and codes never change again"
        );
        assert_eq!(found_by_folded_name, Some(3));
        assert!(
            plan.iter().all(|line| !line.starts_with("SCAN")),
            "sign-in reads two indexes: {plan:?}"
        );
    }

    #[tokio::test]
    async fn a_database_from_a_newer_binary_is_refused_even_with_nothing_pending() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        let backups = directory.path().join("backups");
        migrate_with_backup(&database, &backups).await.unwrap();
        sqlx::query(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
             VALUES (999, 'from a newer binary', 1, x'00', 0)",
        )
        .execute(database.writer())
        .await
        .unwrap();

        let result = migrate_with_backup(&database, &backups).await;
        database.close().await;
        assert!(
            matches!(
                result,
                Err(MigrationError::Migration(
                    sqlx::migrate::MigrateError::VersionMissing(999)
                ))
            ),
            "{result:?}"
        );
        assert!(!backups.exists(), "a refused run must not write a backup");
    }

    #[tokio::test]
    async fn an_existing_backup_is_never_overwritten_and_blocks_the_migration() {
        let directory = tempfile::tempdir().unwrap();
        let database = open_encrypted_database(&directory.path().join("mellow.db"), &test_key())
            .await
            .unwrap();
        sqlx::query("CREATE TABLE legacy (value TEXT)")
            .execute(database.writer())
            .await
            .unwrap();
        let backups = directory.path().join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        std::fs::write(backups.join("pre-migration-1.db"), b"older backup").unwrap();

        let result = migrate_with_backup(&database, &backups).await;
        let has_users_table: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE name = 'users')")
                .fetch_one(database.writer())
                .await
                .unwrap();
        database.close().await;

        assert!(matches!(
            result,
            Err(MigrationError::BackupAlreadyExists { .. })
        ));
        assert!(!has_users_table, "no migration may run without a backup");
        assert_eq!(
            std::fs::read(backups.join("pre-migration-1.db")).unwrap(),
            b"older backup"
        );
    }
}
