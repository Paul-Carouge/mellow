use std::fmt;
use std::path::Path;
use std::time::Duration;

use sqlx::sqlite::{
    SqliteConnectOptions, SqliteConnection, SqliteJournalMode, SqlitePool, SqlitePoolOptions,
    SqliteSynchronous,
};
use sqlx::{ConnectOptions as _, Connection as _};

/// How long a write waits before failing: for the writer connection inside the server, or for
/// the SQLite lock ("database is locked") held by another process such as `mellow-server admin`.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
/// SQLite allows one writer at a time: one connection queues writes in the pool's FIFO order
/// instead of several connections polling for the lock (ARCHITECTURE §4.3).
const WRITER_CONNECTION_COUNT: u32 = 1;
/// Each SQLite connection runs on its own thread, so readers follow the cores: half the hardware
/// threads, from 4 to 8. Measured on 8 cores with 16 writers running (ADR-0024): 4 readers served
/// about 80 % more history reads and 35 % more writes than sqlx's default of 10, probably because
/// 11 connection threads then compete for 8 cores. On 16 hardware threads, once
/// `SQLITE_DEFAULT_MEMSTATUS=0` had removed SQLite's global lock, 8 readers served 1.7 times the
/// history pages of 4 and halved a send's latency behind them (ADR-0024 amendment of 2026-12-10).
const MINIMUM_READER_CONNECTION_COUNT: u32 = 4;
const MAXIMUM_READER_CONNECTION_COUNT: u32 = 8;
const DATABASE_KEY_LENGTH_BYTES: usize = 32;
/// 32 MiB of page cache per connection (negative: KiB), instead of SQLite's 2 MiB. SQLCipher
/// decrypts every page read from disk; with the default cache a message search on 100 000
/// messages took ten times longer re-decrypting the same pages (ADR-0029 measurements). Only
/// pages actually read take memory.
const PAGE_CACHE_SIZE_PRAGMA: &str = "-32768";
/// `SQLITE_NOTADB`: what SQLCipher reports when the key does not decrypt the file.
const SQLITE_NOT_A_DATABASE_ERROR_CODE: &str = "26";

/// The 256-bit SQLCipher key. Never printed, never logged, wiped from memory when dropped.
/// sqlx keeps its own copy of the pragma string for reconnections while the pool lives (ADR-0006).
#[derive(zeroize::ZeroizeOnDrop)]
pub struct DatabaseKey([u8; DATABASE_KEY_LENGTH_BYTES]);

impl DatabaseKey {
    #[must_use]
    pub const fn from_bytes(bytes: [u8; DATABASE_KEY_LENGTH_BYTES]) -> Self {
        Self(bytes)
    }

    /// SQLCipher raw-key syntax, which skips its slow passphrase derivation since the key is already random.
    pub(crate) fn to_sqlcipher_pragma_value(&self) -> String {
        // A nibble is always below 16, so `from_digit` never drops one.
        let key_hex: zeroize::Zeroizing<String> = zeroize::Zeroizing::new(
            self.0
                .iter()
                .flat_map(|byte| [byte >> 4, byte & 0x0F])
                .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
                .collect(),
        );
        format!("\"x'{}'\"", key_hex.as_str())
    }
}

/// Prints nothing of the pools: their connect options hold the raw key.
impl fmt::Debug for Database {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Database { .. }")
    }
}

impl fmt::Debug for DatabaseKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("DatabaseKey(<redacted>)")
    }
}

/// The instance database: one writer connection and a pool of read-only connections.
///
/// Storage functions pick the pool themselves, so the layers above never decide how SQL runs.
/// Cloning is cheap and shares both pools.
#[derive(Clone)]
pub struct Database {
    writer: SqlitePool,
    readers: SqlitePool,
}

impl Database {
    /// The only connection that writes. A transaction holds it until it ends, so never call a
    /// storage function that writes while holding a transaction: it would wait for itself.
    pub(crate) const fn writer(&self) -> &SqlitePool {
        &self.writer
    }

    /// Read-only connections (`query_only`): any write sent to them fails.
    pub(crate) const fn readers(&self) -> &SqlitePool {
        &self.readers
    }

    /// Runs `SELECT 1` on a reader, to tell whether the file still opens and decrypts.
    ///
    /// # Errors
    /// Fails if no reader connection can run the query.
    pub async fn check_that_readers_answer(&self) -> Result<(), StorageError> {
        sqlx::query("SELECT 1").execute(&self.readers).await?;
        Ok(())
    }

    /// Writes a consistent copy of the database to `destination` with `VACUUM INTO`, which
    /// SQLCipher encrypts with the same key. It reads one snapshot of a WAL database, so the server
    /// keeps writing meanwhile. The path is bound as a parameter, never spliced into the SQL.
    ///
    /// # Errors
    /// Fails if `destination` is not UTF-8 (SQLite needs it), exists already, or cannot be written.
    pub async fn write_snapshot(&self, destination: &Path) -> Result<(), StorageError> {
        let destination = destination
            .to_str()
            .ok_or(StorageError::NonUtf8Path)?
            .to_owned();
        sqlx::query("VACUUM INTO ?")
            .bind(destination)
            .execute(&self.writer)
            .await?;
        Ok(())
    }

    /// Closes every connection. Await it before the process exits (see `open_encrypted_database`).
    pub async fn close(&self) {
        self.readers.close().await;
        self.writer.close().await;
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("the database key does not decrypt this file, or the file is not a Mellow database")]
    CannotDecryptDatabase(#[source] sqlx::Error),
    #[error("the SQLite library is not SQLCipher, refusing to store data unencrypted")]
    SqlcipherUnavailable,
    #[error("the path is not valid UTF-8, which SQLite cannot use")]
    NonUtf8Path,
    #[error("database error")]
    Database(#[from] sqlx::Error),
}

/// Opens (or creates) the instance database, encrypted with `key`, in WAL mode with foreign keys enforced.
///
/// # Errors
/// Fails if the linked SQLite is not SQLCipher, if the key does not decrypt an existing file,
/// or if the file cannot be opened.
///
/// Call `Database::close` before the process exits: SQLCipher frees global state at exit, and a
/// connection still closing on a worker thread at that moment crashes the process (seen on macOS).
pub async fn open_encrypted_database(
    path: &Path,
    key: &DatabaseKey,
) -> Result<Database, StorageError> {
    finish_sqlite_global_setup().await?;
    // sqlx applies the `key` pragma before any other statement, as SQLCipher requires.
    // Statement logging is off because the connect pragmas contain the raw key, which sqlx would
    // otherwise log at DEBUG, or at WARN when a statement is slow.
    let key_only_options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .pragma("key", key.to_sqlcipher_pragma_value())
        .disable_statement_logging();

    ensure_sqlcipher_is_linked_and_key_decrypts(&key_only_options).await?;
    open_pools(key_only_options).await
}

/// The test twin of `open_encrypted_database` that logs every statement at TRACE (target
/// `sqlx::query`), so a test can count and explain the queries a request runs
/// (`query_report`). Test keys are fixed and worthless, so logging the key pragma leaks nothing.
#[cfg(test)]
pub(crate) async fn open_encrypted_database_logging_statements(
    path: &Path,
    key: &DatabaseKey,
) -> Result<Database, StorageError> {
    finish_sqlite_global_setup().await?;
    let key_only_options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .pragma("key", key.to_sqlcipher_pragma_value())
        .log_statements("trace".parse().unwrap())
        // Every statement at TRACE, never a second (slow) event for the same one.
        .log_slow_statements("off".parse().unwrap(), Duration::from_secs(3_600));
    ensure_sqlcipher_is_linked_and_key_decrypts(&key_only_options).await?;
    open_pools(key_only_options).await
}

/// How many reader connections a host with `hardware_threads` gets: half of them, from
/// `MINIMUM_READER_CONNECTION_COUNT` to `MAXIMUM_READER_CONNECTION_COUNT`.
fn reader_connection_count_for(hardware_threads: usize) -> u32 {
    u32::try_from(hardware_threads / 2)
        .unwrap_or(u32::MAX)
        .clamp(
            MINIMUM_READER_CONNECTION_COUNT,
            MAXIMUM_READER_CONNECTION_COUNT,
        )
}

/// The writer, then the readers, both keyed by `key_only_options` (ADR-0024).
async fn open_pools(key_only_options: SqliteConnectOptions) -> Result<Database, StorageError> {
    let pool_options = key_only_options
        .journal_mode(SqliteJournalMode::Wal)
        // WAL syncs at checkpoints only: a crash loses nothing, a power cut at most the last
        // commits, never the file. Commits are 39 times faster on the owner's Linux host (ADR-0024).
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        // Deleted messages are overwritten on disk instead of lingering in free pages, which the
        // file, backups and anyone holding the key could otherwise recover.
        .pragma("secure_delete", "ON")
        .pragma("cache_size", PAGE_CACHE_SIZE_PRAGMA)
        .busy_timeout(BUSY_TIMEOUT);
    // The writer opens first, so the file is in WAL mode before any reader connects.
    let writer = SqlitePoolOptions::new()
        .max_connections(WRITER_CONNECTION_COUNT)
        // Fail queued writes as fast as before the single writer, not after sqlx's default 30 s.
        .acquire_timeout(BUSY_TIMEOUT)
        .connect_with(pool_options.clone())
        .await?;
    let hardware_threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let readers = match SqlitePoolOptions::new()
        .max_connections(reader_connection_count_for(hardware_threads))
        // When every reader is taken, answer busy quickly instead of after sqlx's default 30 s.
        .acquire_timeout(BUSY_TIMEOUT)
        .connect_with(pool_options.pragma("query_only", "ON"))
        .await
    {
        Ok(readers) => readers,
        Err(error) => {
            writer.close().await;
            return Err(error.into());
        }
    };
    Ok(Database { writer, readers })
}

/// Opens one throwaway in-memory connection, once per process, before any database is keyed.
///
/// SQLite's first use in a process marks the library initialised, then runs SQLCipher's own set-up
/// (`sqlcipher_extra_init`) outside its lock. A connection opened on another thread meanwhile sees
/// SQLite initialised and its `PRAGMA key` fails with SQLCipher's "PRAGMA key requires a key of one
/// or more characters" (`SQLITE_ERROR`), whatever the key. That set-up completes before the first
/// open returns, so the other openers wait here for that first open.
pub(crate) async fn finish_sqlite_global_setup() -> Result<(), StorageError> {
    static SQLITE_GLOBAL_SETUP: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();
    SQLITE_GLOBAL_SETUP
        .get_or_try_init(|| async {
            let connection = SqliteConnectOptions::new()
                .in_memory(true)
                .connect()
                .await?;
            connection.close().await
        })
        .await?;
    Ok(())
}

/// Runs the checks on one connection that is always closed before returning, so no connection is
/// left closing in the background (see the shutdown hazard above), and nothing is written to a
/// database that a plain SQLite or a wrong key would corrupt.
async fn ensure_sqlcipher_is_linked_and_key_decrypts(
    key_only_options: &SqliteConnectOptions,
) -> Result<(), StorageError> {
    // Only the `key` and `foreign_keys` pragmas run here; neither reads the file, so a wrong key
    // cannot fail this step and leave a half-open connection behind.
    let mut connection = key_only_options
        .connect()
        .await
        .map_err(classify_open_error)?;
    let verification = verify_sqlcipher_and_key(&mut connection).await;
    let closing = connection.close().await;
    verification?;
    Ok(closing?)
}

async fn verify_sqlcipher_and_key(connection: &mut SqliteConnection) -> Result<(), StorageError> {
    let cipher_version: Option<String> = sqlx::query_scalar("PRAGMA cipher_version")
        .fetch_optional(&mut *connection)
        .await?;
    if cipher_version.is_none_or(|version| version.is_empty()) {
        return Err(StorageError::SqlcipherUnavailable);
    }
    // The first read of the schema is where SQLCipher actually decrypts a page.
    sqlx::query("SELECT count(*) FROM sqlite_schema")
        .execute(&mut *connection)
        .await
        .map_err(classify_open_error)?;
    Ok(())
}

fn classify_open_error(error: sqlx::Error) -> StorageError {
    match &error {
        sqlx::Error::Database(database_error)
            if database_error.code().as_deref() == Some(SQLITE_NOT_A_DATABASE_ERROR_CODE) =>
        {
            StorageError::CannotDecryptDatabase(error)
        }
        _ => StorageError::Database(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQLITE_PLAINTEXT_HEADER: &[u8] = b"SQLite format 3\0";

    fn key_filled_with(byte: u8) -> DatabaseKey {
        DatabaseKey::from_bytes([byte; DATABASE_KEY_LENGTH_BYTES])
    }

    #[tokio::test]
    async fn data_round_trips_with_the_right_key_and_the_file_is_not_plaintext() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("mellow.db");

        let pool = open_encrypted_database(&path, &key_filled_with(7))
            .await
            .unwrap();
        sqlx::query("CREATE TABLE notes (body TEXT NOT NULL)")
            .execute(pool.writer())
            .await
            .unwrap();
        sqlx::query("INSERT INTO notes (body) VALUES ('a secret message')")
            .execute(pool.writer())
            .await
            .unwrap();
        // Checkpoint so the row lands in the main file, not only in the WAL.
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(pool.writer())
            .await
            .unwrap();
        pool.close().await;

        let raw_file = std::fs::read(&path).unwrap();
        assert!(!raw_file.starts_with(SQLITE_PLAINTEXT_HEADER));
        assert!(
            !raw_file
                .windows(16)
                .any(|window| window == b"a secret message")
        );

        let reopened = open_encrypted_database(&path, &key_filled_with(7))
            .await
            .unwrap();
        let body: String = sqlx::query_scalar("SELECT body FROM notes")
            .fetch_one(reopened.writer())
            .await
            .unwrap();
        assert_eq!(body, "a secret message");
        reopened.close().await;
    }

    async fn integer_pragma(pool: &SqlitePool, pragma_query: &'static str) -> i64 {
        sqlx::query_scalar(pragma_query)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn every_connection_uses_wal_normal_sync_secure_delete_foreign_keys_and_a_large_page_cache()
     {
        let directory = tempfile::tempdir().unwrap();
        let database =
            open_encrypted_database(&directory.path().join("mellow.db"), &key_filled_with(3))
                .await
                .unwrap();
        for pool in [database.writer(), database.readers()] {
            let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode")
                .fetch_one(pool)
                .await
                .unwrap();
            assert_eq!(journal_mode, "wal");
            // 1 is NORMAL.
            assert_eq!(integer_pragma(pool, "PRAGMA synchronous").await, 1);
            assert_eq!(integer_pragma(pool, "PRAGMA secure_delete").await, 1);
            assert_eq!(integer_pragma(pool, "PRAGMA foreign_keys").await, 1);
            assert_eq!(
                integer_pragma(pool, "PRAGMA cache_size").await.to_string(),
                PAGE_CACHE_SIZE_PRAGMA
            );
        }
        database.close().await;
    }

    #[tokio::test]
    async fn sqlcipher_is_built_without_its_global_memory_statistics_lock() {
        let directory = tempfile::tempdir().unwrap();
        let database =
            open_encrypted_database(&directory.path().join("mellow.db"), &key_filled_with(5))
                .await
                .unwrap();
        let compile_options: Vec<String> = sqlx::query_scalar("PRAGMA compile_options")
            .fetch_all(database.readers())
            .await
            .unwrap();
        database.close().await;
        // Set by `.cargo/config.toml` (`LIBSQLITE3_FLAGS`): a build that loses it halves reads.
        assert!(
            compile_options
                .iter()
                .any(|option| option == "DEFAULT_MEMSTATUS=0"),
            "{compile_options:?}"
        );
    }

    #[tokio::test]
    async fn readers_refuse_writes_and_the_writer_is_a_single_connection() {
        let directory = tempfile::tempdir().unwrap();
        let database =
            open_encrypted_database(&directory.path().join("mellow.db"), &key_filled_with(4))
                .await
                .unwrap();
        sqlx::query("CREATE TABLE notes (body TEXT)")
            .execute(database.writer())
            .await
            .unwrap();

        let write_on_reader = sqlx::query("INSERT INTO notes (body) VALUES ('no')")
            .execute(database.readers())
            .await;
        let writer_connection_limit = database.writer().options().get_max_connections();
        let reader_acquire_timeout = database.readers().options().get_acquire_timeout();
        database.close().await;

        assert!(write_on_reader.is_err(), "a reader accepted a write");
        assert_eq!(writer_connection_limit, WRITER_CONNECTION_COUNT);
        assert_eq!(reader_acquire_timeout, BUSY_TIMEOUT);
    }

    #[test]
    fn readers_follow_half_the_hardware_threads_from_four_to_eight() {
        assert_eq!(reader_connection_count_for(1), 4);
        assert_eq!(
            reader_connection_count_for(8),
            4,
            "ADR-0024's 8-core measurement"
        );
        assert_eq!(reader_connection_count_for(12), 6);
        assert_eq!(reader_connection_count_for(16), 8);
        assert_eq!(reader_connection_count_for(128), 8);
    }

    #[tokio::test]
    async fn debug_output_of_the_database_never_shows_the_key() {
        let directory = tempfile::tempdir().unwrap();
        let database =
            open_encrypted_database(&directory.path().join("mellow.db"), &key_filled_with(0xAB))
                .await
                .unwrap();
        let printed = format!("{database:?}");
        database.close().await;
        assert!(
            !printed
                .to_lowercase()
                .contains(&"ab".repeat(DATABASE_KEY_LENGTH_BYTES))
        );
    }

    #[tokio::test]
    async fn opening_with_a_wrong_key_reports_a_decryption_error() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("mellow.db");
        let pool = open_encrypted_database(&path, &key_filled_with(1))
            .await
            .unwrap();
        sqlx::query("CREATE TABLE notes (body TEXT)")
            .execute(pool.writer())
            .await
            .unwrap();
        pool.close().await;

        let result = open_encrypted_database(&path, &key_filled_with(2)).await;
        assert!(
            matches!(result, Err(StorageError::CannotDecryptDatabase(_))),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn an_unopenable_path_is_not_reported_as_a_wrong_key() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("missing-directory").join("mellow.db");

        let result = open_encrypted_database(&path, &key_filled_with(1)).await;
        assert!(
            matches!(result, Err(StorageError::Database(_))),
            "{result:?}"
        );
    }

    #[test]
    fn key_is_never_printed() {
        assert_eq!(
            format!("{:?}", key_filled_with(0xAB)),
            "DatabaseKey(<redacted>)"
        );
    }

    #[test]
    fn pragma_value_uses_raw_key_syntax() {
        let value = key_filled_with(0x0F).to_sqlcipher_pragma_value();
        assert_eq!(
            value,
            format!("\"x'{}'\"", "0f".repeat(DATABASE_KEY_LENGTH_BYTES))
        );
    }
}
