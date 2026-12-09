//! Diagnostic, not a guard: counts the SQL statements each hot route and an identify run, and
//! prints `EXPLAIN QUERY PLAN` for every distinct one, flagging full scans and temporary
//! B-trees (docs/performance/2026-12/server.md). Run it with
//! `cargo test -p mellow-server query_report -- --ignored --nocapture`.
//!
//! Statements are caught from sqlx's own statement log (target `sqlx::query`), which only the
//! database opened by `open_encrypted_database_logging_statements` emits; every other test's
//! database keeps logging off, so tests running alongside do not pollute the counts.

// A report printed for a person reading the test's output.
#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::{Mutex, Once};

use axum::http::StatusCode;
use mellow_protocol::{CreateGuildRequest, CreateInviteRequest, Message, Snowflake};
use sqlx::Row as _;
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::SubscriberExt as _;

use crate::domain::account_rules::RegistrationMode;
use crate::domain::accounts::tests::register_request;
use crate::domain::clock::now_unix_milliseconds;
use crate::http::test_support::{authorized, send, test_state};
use crate::storage::{DatabaseKey, migrate_with_backup};

static CAPTURED_STATEMENTS: Mutex<Vec<CapturedStatement>> = Mutex::new(Vec::new());
static INSTALL_CAPTURE: Once = Once::new();

#[derive(Debug, Clone)]
struct CapturedStatement {
    sql: String,
    rows_returned: u64,
}

/// Keeps the statements sqlx logs; installed once as the process's global subscriber, since
/// sqlx logs from each connection's own worker thread.
struct StatementCapture;

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for StatementCapture {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        if event.metadata().target() != "sqlx::query" {
            return;
        }
        let mut fields = StatementFields::default();
        event.record(&mut fields);
        // sqlx leaves `db.statement` empty when the summary (four words) is the whole statement.
        let sql = if fields.statement.trim().is_empty() {
            fields.summary
        } else {
            fields.statement.trim().to_owned()
        };
        CAPTURED_STATEMENTS.lock().unwrap().push(CapturedStatement {
            sql,
            rows_returned: fields.rows_returned,
        });
    }
}

#[derive(Default)]
struct StatementFields {
    summary: String,
    statement: String,
    rows_returned: u64,
}

impl Visit for StatementFields {
    fn record_str(&mut self, field: &Field, value: &str) {
        match field.name() {
            "summary" => value.clone_into(&mut self.summary),
            "db.statement" => value.clone_into(&mut self.statement),
            _ => {}
        }
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        if field.name() == "rows_returned" {
            self.rows_returned = value;
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        match field.name() {
            "summary" => self.summary = format!("{value:?}").trim_matches('"').to_owned(),
            "db.statement" => {
                self.statement = format!("{value:?}")
                    .trim_matches('"')
                    .replace("\\n", "\n")
                    .replace("\\\"", "\"");
            }
            _ => {}
        }
    }
}

fn install_capture() {
    INSTALL_CAPTURE.call_once(|| {
        let subscriber = tracing_subscriber::registry().with(StatementCapture);
        tracing::subscriber::set_global_default(subscriber).unwrap();
    });
}

/// Statements run since the last call, connection set-up pragmas left out.
fn take_statements() -> Vec<CapturedStatement> {
    std::mem::take(&mut *CAPTURED_STATEMENTS.lock().unwrap())
        .into_iter()
        .filter(|statement| !statement.sql.to_ascii_uppercase().starts_with("PRAGMA"))
        .collect()
}

/// Plans keyed by statement, filled as routes run, printed at the end.
type PlansByStatement = BTreeMap<String, Vec<String>>;

async fn record_step(
    label: &str,
    statements: Vec<CapturedStatement>,
    database: &crate::storage::Database,
    plans: &mut PlansByStatement,
) {
    let rows: u64 = statements
        .iter()
        .map(|statement| statement.rows_returned)
        .sum();
    let mut distinct: Vec<&str> = statements
        .iter()
        .map(|statement| statement.sql.as_str())
        .collect();
    distinct.sort_unstable();
    distinct.dedup();
    println!(
        "{label:<44} statements={:>3} distinct={:>3} rows={rows:>5}",
        statements.len(),
        distinct.len()
    );
    // Each statement's opening words and how often it ran, in first-run order.
    let mut runs_by_opening: Vec<(String, usize)> = Vec::new();
    for statement in &statements {
        let opening = statement
            .sql
            .split_whitespace()
            .take(12)
            .collect::<Vec<_>>()
            .join(" ");
        match runs_by_opening
            .iter_mut()
            .find(|(known, _)| *known == opening)
        {
            Some((_, runs)) => *runs += 1,
            None => runs_by_opening.push((opening, 1)),
        }
    }
    for (opening, runs) in runs_by_opening {
        println!("    {runs:>3} x {opening}");
    }
    for sql in distinct {
        if plans.contains_key(sql) || !is_explainable(sql) {
            continue;
        }
        let plan = sqlx::raw_sql(sqlx::AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")))
            .fetch_all(database.writer())
            .await
            .map_or_else(
                |error| vec![format!("(not explained: {error})")],
                |rows| {
                    rows.iter()
                        .map(|row| row.get::<String, _>("detail"))
                        .collect()
                },
            );
        plans.insert(sql.to_owned(), plan);
    }
}

fn is_explainable(sql: &str) -> bool {
    let first_word = sql
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    matches!(
        first_word.as_str(),
        "SELECT" | "WITH" | "INSERT" | "UPDATE" | "DELETE" | "REPLACE"
    )
}

/// A plan step that reads a whole table, or sorts outside an index.
fn is_costly_plan_step(step: &str) -> bool {
    (step.starts_with("SCAN")
        && !step.contains("USING COVERING INDEX")
        && !step.contains("json_each"))
        || step.contains("TEMP B-TREE")
}

fn send_request(
    content: &str,
    reply_to_id: Option<Snowflake>,
) -> mellow_protocol::SendMessageRequest {
    serde_json::from_value(serde_json::json!({
        "content": content,
        "reply_to_id": reply_to_id,
        "nonce": null,
    }))
    .unwrap()
}

/// A community shaped like the bench seed (`tools/mellow-bench`), smaller: an owner in 6 guilds
/// of 50 channels, 40 members in the main one, 120 messages with replies, mentions and reactions.
struct Community {
    state: crate::http::AppState,
    owner_token: String,
    member_token: String,
    main_guild_id: Snowflake,
    channel_id: Snowflake,
    newest_message_id: Snowflake,
    middle_message_id: Snowflake,
}

fn fifty_channels_in_five_categories() -> Vec<mellow_protocol::InitialCategory> {
    (0..5)
        .map(|category| {
            let channels: Vec<_> = (0..10)
                .map(|channel| {
                    serde_json::json!({
                        "name": format!("channel-{category}{channel}"),
                        "topic": "builds, maps and voice",
                    })
                })
                .collect();
            serde_json::from_value(
                serde_json::json!({"name": format!("Category {category}"), "channels": channels}),
            )
            .unwrap()
        })
        .collect()
}

async fn seeded_community(database: crate::storage::Database) -> Community {
    let state = test_state(database, RegistrationMode::Open);
    let now = now_unix_milliseconds;
    let mut sessions = Vec::new();
    for index in 0..41 {
        let name = format!("member{index:02}");
        let session = state
            .accounts
            .register(
                register_request(&name, &format!("{name}@example.org")),
                now(),
            )
            .await
            .unwrap();
        sessions.push(session);
    }
    let owner = sessions[0].user.id;
    let categories = fifty_channels_in_five_categories();
    let mut guilds = Vec::new();
    for number in 0..6 {
        let request = CreateGuildRequest {
            name: format!("Guild {number}"),
            initial_categories: Some(categories.clone()),
        };
        guilds.push(
            state
                .guilds
                .create_guild(owner, false, request, now())
                .await
                .unwrap(),
        );
    }
    let main = &guilds[0];
    let text_channel_ids: Vec<Snowflake> = main
        .channels
        .iter()
        .filter(|channel| channel.kind == mellow_protocol::ChannelKind::Text)
        .map(|channel| channel.id)
        .collect();
    let channel_id = text_channel_ids[0];
    let invite = state
        .guilds
        .create_invite(owner, main.id, CreateInviteRequest::default(), now())
        .await
        .unwrap();
    for session in &sessions[1..] {
        state
            .guilds
            .join_with_invite(session.user.id, &invite.code, now())
            .await
            .unwrap();
    }
    let mut sent: Vec<Message> = Vec::new();
    for number in 0..120 {
        let author = sessions[1 + number % 40].user.id;
        let content = match number % 10 {
            0 => format!("@member{:02} release tonight?", 1 + (number * 7) % 40),
            _ => format!("message {number}: the release build works again after the update"),
        };
        let reply_to_id = (number % 6 == 5).then(|| sent[number - 1].id);
        let message = state
            .messages
            .send(
                author,
                channel_id,
                send_request(&content, reply_to_id),
                now(),
            )
            .await
            .unwrap();
        if number.is_multiple_of(4) {
            state
                .messages
                .add_reaction(sessions[2].user.id, channel_id, message.id, "👍")
                .await
                .unwrap();
        }
        sent.push(message);
    }
    let newest_message_id = sent[sent.len() - 1].id;
    for read_channel_id in text_channel_ids.iter().take(10) {
        let acknowledgement =
            serde_json::from_value(serde_json::json!({"last_read_message_id": newest_message_id}))
                .unwrap();
        // Channels other than the first hold no message: their acknowledgement is refused.
        let _ = state
            .messages
            .acknowledge_read_state(owner, *read_channel_id, acknowledgement)
            .await;
    }
    Community {
        state,
        owner_token: sessions[0].token.clone(),
        member_token: sessions[1].token.clone(),
        main_guild_id: main.id,
        channel_id,
        newest_message_id,
        middle_message_id: sent[60].id,
    }
}

/// Label, method, path, whether the owner (6 guilds) asks, and the JSON body.
fn hot_routes(
    community: &Community,
) -> Vec<(
    &'static str,
    &'static str,
    String,
    bool,
    Option<serde_json::Value>,
)> {
    let Community {
        main_guild_id: guild,
        channel_id: channel,
        newest_message_id: newest,
        middle_message_id: middle,
        ..
    } = community;
    vec![
        (
            "history page (50)",
            "GET",
            format!("/api/v1/channels/{channel}/messages?limit=50"),
            false,
            None,
        ),
        (
            "history page before= (50)",
            "GET",
            format!("/api/v1/channels/{channel}/messages?limit=50&before={middle}"),
            false,
            None,
        ),
        (
            "guild (50 channels)",
            "GET",
            format!("/api/v1/guilds/{guild}"),
            false,
            None,
        ),
        (
            "members (41)",
            "GET",
            format!("/api/v1/guilds/{guild}/members"),
            false,
            None,
        ),
        (
            "read states (owner, 6 guilds)",
            "GET",
            "/api/v1/users/@me/read-states".to_owned(),
            true,
            None,
        ),
        (
            "my guilds (owner, 6)",
            "GET",
            "/api/v1/users/@me/guilds".to_owned(),
            true,
            None,
        ),
        (
            "current user",
            "GET",
            "/api/v1/users/@me".to_owned(),
            false,
            None,
        ),
        (
            "send message",
            "POST",
            format!("/api/v1/channels/{channel}/messages"),
            false,
            Some(
                serde_json::json!({"content": "release notes are up", "reply_to_id": null, "nonce": "n-1"}),
            ),
        ),
        (
            "acknowledge read state",
            "PUT",
            format!("/api/v1/channels/{channel}/read-state"),
            false,
            Some(serde_json::json!({"last_read_message_id": newest})),
        ),
        (
            "typing",
            "POST",
            format!("/api/v1/channels/{channel}/typing"),
            false,
            None,
        ),
        (
            "search `release`",
            "POST",
            format!("/api/v1/guilds/{guild}/messages/search"),
            false,
            Some(serde_json::json!({"q": "release"})),
        ),
    ]
}

/// The statements of one identify each, as a member of 1 guild and as the owner of 6.
async fn record_identifies(
    community: &Community,
    database: &crate::storage::Database,
    plans: &mut PlansByStatement,
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(crate::commands::serve_until_shutdown(
        listener,
        community.state.clone(),
        std::future::pending(),
    ));
    for (label, token) in [
        ("identify, member of 1 guild", &community.member_token),
        ("identify, owner of 6 guilds", &community.owner_token),
    ] {
        let (socket, _) = crate::gateway::tests::identified(address, token).await;
        drop(socket);
        take_statements();
        let (socket, _) = crate::gateway::tests::identified(address, token).await;
        // READY is sent once its reads are done: nothing after it belongs to the identify.
        record_step(label, take_statements(), database, plans).await;
        drop(socket);
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "diagnostic report: run with --ignored --nocapture"]
async fn query_report() {
    install_capture();
    let directory = tempfile::tempdir().unwrap();
    let database = crate::storage::open_encrypted_database_logging_statements(
        &directory.path().join("mellow.db"),
        &DatabaseKey::from_bytes([3; 32]),
    )
    .await
    .unwrap();
    migrate_with_backup(&database, &directory.path().join("backups"))
        .await
        .unwrap();
    let community = seeded_community(database.clone()).await;

    let mut plans = PlansByStatement::new();
    println!("\nSQL statements per request (after one warm-up request each)");
    for (label, method, path, is_owner, body) in hot_routes(&community) {
        let token = if is_owner {
            &community.owner_token
        } else {
            &community.member_token
        };
        // Warm-up: pool connections open (pragmas) outside the count.
        let (status, _) = send(
            &community.state,
            authorized(method, &path, token, body.clone()),
        )
        .await;
        assert!(status.is_success(), "{label}: {status}");
        take_statements();
        let (status, _) = send(&community.state, authorized(method, &path, token, body)).await;
        assert!(
            status.is_success() || status == StatusCode::TOO_MANY_REQUESTS,
            "{label}: {status}"
        );
        record_step(label, take_statements(), &database, &mut plans).await;
    }
    record_identifies(&community, &database, &mut plans).await;

    println!("\nQuery plans with a full scan or a temporary B-tree");
    for (sql, plan) in &plans {
        if plan.iter().any(|step| is_costly_plan_step(step)) {
            println!(
                "---\n{}\n  {}",
                sql.split_whitespace().collect::<Vec<_>>().join(" "),
                plan.join("\n  ")
            );
        }
    }
    println!("\n{} distinct statements explained", plans.len());
    database.close().await;
}
