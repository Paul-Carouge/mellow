//! Archiving and deleting conversations over HTTP (ADR-0070).

use axum::http::HeaderValue;
use mellow_protocol::{
    ApiErrorBody, ApiErrorCode, Attachment, DirectMessageChannel, Message, Snowflake,
};

use crate::domain::account_rules::RegistrationMode;
use crate::domain::accounts::tests::migrated_database;
use crate::http::test_support::*;
use crate::http::*;

/// The guild's owner and its guest (who may message each other), their conversation and ids.
async fn conversation_of_owner_and_guest(
    state: &AppState,
) -> (String, String, Snowflake, Snowflake, Snowflake) {
    let (owner, guest, _, guest_id) = guild_with_guest(state).await;
    let (_, body) = send(
        state,
        authorized(
            "POST",
            "/api/v1/users/@me/channels",
            &owner,
            Some(serde_json::json!({"recipient_id": guest_id.to_string()})),
        ),
    )
    .await;
    let conversation: DirectMessageChannel = json(&body);
    let (_, body) = send(state, authorized("GET", "/api/v1/users/@me", &owner, None)).await;
    let owner_id = json::<mellow_protocol::CurrentUser>(&body).id;
    (owner, guest, conversation.id, owner_id, guest_id)
}

async fn upload(
    state: &AppState,
    channel_id: Snowflake,
    token: &str,
    bytes: Vec<u8>,
) -> Attachment {
    let mut request = picture_request(
        "POST",
        &format!("/api/v1/channels/{channel_id}/attachments"),
        token,
        bytes,
    );
    request
        .headers_mut()
        .insert("x-mellow-file-name", HeaderValue::from_static("notes.txt"));
    let (status, body) = send(state, request).await;
    assert!(
        status.is_success(),
        "{status} {}",
        String::from_utf8_lossy(&body)
    );
    json(&body)
}

async fn post_message(
    state: &AppState,
    channel_id: Snowflake,
    token: &str,
    body: serde_json::Value,
) -> Message {
    let (status, body) = send(
        state,
        authorized(
            "POST",
            &format!("/api/v1/channels/{channel_id}/messages"),
            token,
            Some(body),
        ),
    )
    .await;
    assert!(
        status.is_success(),
        "{status} {}",
        String::from_utf8_lossy(&body)
    );
    json(&body)
}

async fn put(state: &AppState, path: &str, token: &str, body: Option<serde_json::Value>) {
    let (status, body) = send(state, authorized("PUT", path, token, body)).await;
    assert!(
        status.is_success(),
        "{path}: {status} {}",
        String::from_utf8_lossy(&body)
    );
}

async fn conversations_of(state: &AppState, user_id: Snowflake) -> Vec<DirectMessageChannel> {
    state
        .messages
        .list_direct_message_channels(user_id)
        .await
        .unwrap()
}

/// Rows left about the conversation in every table holding a `channel_id` or a `message_id`, so
/// a table added later is checked too, plus the conversation and its messages themselves.
async fn rows_left_about(
    database: &crate::storage::Database,
    channel_id: Snowflake,
    message_ids: &[Snowflake],
) -> Vec<(String, i64)> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' \
         AND name NOT LIKE 'messages_fts%' AND name != '_sqlx_migrations'",
    )
    .fetch_all(database.readers())
    .await
    .unwrap();
    let message_ids = format!(
        "[{}]",
        message_ids
            .iter()
            .map(|id| id.raw().to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    let mut left = Vec::new();
    for table in tables {
        let columns: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?)")
            .bind(&table)
            .fetch_all(database.readers())
            .await
            .unwrap();
        let mut conditions = Vec::new();
        if columns.iter().any(|column| column == "channel_id") {
            conditions.push(format!("channel_id = {}", channel_id.raw()));
        }
        if columns.iter().any(|column| column == "message_id") {
            conditions.push(format!(
                "message_id IN (SELECT value FROM json_each('{message_ids}'))"
            ));
        }
        if table == "channels" {
            conditions.push(format!("id = {}", channel_id.raw()));
        }
        if table == "messages" {
            conditions.push(format!(
                "id IN (SELECT value FROM json_each('{message_ids}'))"
            ));
        }
        if conditions.is_empty() {
            continue;
        }
        let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM \"{table}\" WHERE {}",
            conditions.join(" OR ")
        )))
        .fetch_one(database.readers())
        .await
        .unwrap();
        left.push((table, count));
    }
    left
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // One scenario: everything a conversation holds, then its deletion.
async fn deleting_a_conversation_leaves_no_row_and_no_file_but_what_a_forward_elsewhere_holds() {
    use crate::domain::image_processing::tests::{encoded, photo};

    let (_directory, database) = migrated_database().await;
    let state = test_state(database.clone(), RegistrationMode::Open);
    let (owner, guest, conversation, owner_id, guest_id) =
        conversation_of_owner_and_guest(&state).await;
    let (_, body) = send(
        &state,
        authorized("GET", "/api/v1/users/@me/guilds", &owner, None),
    )
    .await;
    let guild_id = json::<Vec<mellow_protocol::GuildSummary>>(&body)[0].id;
    let (_, body) = send(
        &state,
        authorized("GET", &format!("/api/v1/guilds/{guild_id}"), &owner, None),
    )
    .await;
    let general = json::<mellow_protocol::Guild>(&body).channels[1].id;

    // A file forwarded elsewhere, a picture with its preview, and an upload never sent.
    let forwarded_file = upload(&state, conversation, &owner, b"kept notes".to_vec()).await;
    let picture = upload(
        &state,
        conversation,
        &guest,
        encoded(&photo(1_200, 150), image::ImageFormat::Jpeg, None),
    )
    .await;
    state.attachments.optimize(picture.id).await.unwrap();
    upload(&state, conversation, &owner, b"draft".to_vec()).await;
    let mut messages = vec![
        post_message(
            &state,
            conversation,
            &owner,
            serde_json::json!({"content": "zanzibar", "attachment_ids": [forwarded_file.id.to_string()]}),
        )
        .await,
        post_message(
            &state,
            conversation,
            &guest,
            serde_json::json!({"content": format!("<@{owner_id}> look"), "attachment_ids": [picture.id.to_string()]}),
        )
        .await,
    ];
    let poll = post_message(
        &state,
        conversation,
        &owner,
        serde_json::json!({"content": "", "poll": {"question": "Where?", "answers": ["Here", "There"], "duration_hours": 1}}),
    )
    .await;
    let checklist = post_message(
        &state,
        conversation,
        &owner,
        serde_json::json!({"content": "", "checklist": {"title": "Pack", "items": ["Tent"]}}),
    )
    .await;
    messages.push(
        post_message(
            &state,
            conversation,
            &guest,
            serde_json::json!({"content": "", "progress_bar": {"label": "Done", "value": 1, "maximum": 3}}),
        )
        .await,
    );
    let (first, second) = (messages[0].id, messages[1].id);
    put(
        &state,
        &format!(
            "/api/v1/channels/{conversation}/messages/{}/poll/answers/{}/votes/@me",
            poll.id,
            poll.poll.as_ref().unwrap().answers[0].id
        ),
        &guest,
        None,
    )
    .await;
    put(
        &state,
        &format!(
            "/api/v1/channels/{conversation}/messages/{}/checklist/items/{}/check",
            checklist.id,
            checklist.checklist.as_ref().unwrap().items[0].id
        ),
        &guest,
        None,
    )
    .await;
    messages.extend([poll, checklist]);
    put(
        &state,
        &format!("/api/v1/channels/{conversation}/messages/{first}/reactions/%F0%9F%91%8D/@me"),
        &guest,
        None,
    )
    .await;
    put(
        &state,
        &format!("/api/v1/channels/{conversation}/pins/{first}"),
        &guest,
        None,
    )
    .await;
    put(
        &state,
        &format!("/api/v1/channels/{conversation}/read-state"),
        &guest,
        Some(serde_json::json!({"last_read_message_id": first.to_string()})),
    )
    .await;
    put(
        &state,
        &format!("/api/v1/conversations/{conversation}/archive"),
        &guest,
        None,
    )
    .await;
    // A call record and a link preview, written as their jobs would.
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO call_messages (message_id) VALUES ({second}); \
         INSERT INTO call_message_participants (message_id, user_id) VALUES ({second}, {guest_id}); \
         INSERT INTO link_previews (id, url_sha256, url, is_empty, fetched_at_unix_milliseconds, \
             expires_at_unix_milliseconds) VALUES (1, zeroblob(32), 'https://example.org', 1, 0, 0); \
         INSERT INTO message_link_previews (message_id, position, link_preview_id) \
             VALUES ({first}, 0, 1);"
    )))
    .execute(database.writer())
    .await
    .unwrap();
    // The forward copies the first message's file into the guild.
    post_message(
        &state,
        general,
        &owner,
        serde_json::json!({"content": "", "forwarded_from": {"channel_id": conversation.to_string(), "message_id": first.to_string()}}),
    )
    .await;
    let message_ids: Vec<Snowflake> = messages.iter().map(|message| message.id).collect();
    let files_before = state.attachments.stored_file_ids().await;
    let rows_before = rows_left_about(&database, conversation, &message_ids).await;

    let mut owner_events = {
        let (key, events) = state.events.register_session(owner_id, [9; 32], 8).unwrap();
        state.events.activate_session(key, &[]);
        events
    };
    // The guest, who did not open it, deletes it for both.
    let (status, _) = send(
        &state,
        authorized(
            "DELETE",
            &format!("/api/v1/conversations/{conversation}"),
            &guest,
            None,
        ),
    )
    .await;
    // Accepted at once; the work goes on in the background (ADR-0070).
    state.attachments.wait_for_conversation_deletions().await;
    let rows_after = rows_left_about(&database, conversation, &message_ids).await;
    let files_after = state.attachments.stored_file_ids().await;
    let forward_files: Vec<Snowflake> = sqlx::query_as::<_, (i64, Option<i64>)>(
        "SELECT COALESCE(file_id, id), preview_file_id FROM attachments",
    )
    .fetch_all(database.readers())
    .await
    .unwrap()
    .into_iter()
    .flat_map(|(file_id, preview_id)| std::iter::once(file_id).chain(preview_id))
    .map(|id| Snowflake::from_raw(u64::try_from(id).unwrap()))
    .collect();
    let search_hits: Vec<i64> =
        sqlx::query_scalar("SELECT rowid FROM messages_fts WHERE messages_fts MATCH 'zanzibar'")
            .fetch_all(database.readers())
            .await
            .unwrap();
    // The forward in the guild keeps its own copy of the words.
    let search_hits: Vec<i64> = search_hits
        .into_iter()
        .filter(|hit| {
            message_ids
                .iter()
                .any(|id| i64::try_from(id.raw()) == Ok(*hit))
        })
        .collect();
    let owner_heard = owner_events
        .try_recv()
        .map(|event| event.payload_json.clone());
    let (again, _) = send(
        &state,
        authorized(
            "DELETE",
            &format!("/api/v1/conversations/{conversation}"),
            &owner,
            None,
        ),
    )
    .await;
    let owner_lists = conversations_of(&state, owner_id).await;
    database.close().await;

    assert_eq!(status, StatusCode::ACCEPTED);
    // Every table the scenario wrote to held something before.
    for table in [
        "messages",
        "channels",
        "attachments",
        "message_reactions",
        "message_link_previews",
        "polls",
        "poll_answers",
        "poll_votes",
        "checklists",
        "checklist_items",
        "progress_bars",
        "call_messages",
        "call_message_participants",
        "read_states",
        "direct_message_participants",
        "direct_message_pairs",
        "conversation_archives",
    ] {
        assert!(
            rows_before
                .iter()
                .any(|(name, count)| name == table && *count > 0),
            "the scenario wrote to {table}: {rows_before:?}"
        );
    }
    assert!(
        rows_after.iter().all(|(_, count)| *count == 0),
        "rows left: {rows_after:?}"
    );
    assert_eq!(
        search_hits,
        Vec::<i64>::new(),
        "its words left the search index"
    );
    assert_eq!(files_before.len(), 4, "two files, a preview and a draft");
    let mut files_after = files_after;
    files_after.sort_unstable_by_key(|id| id.raw());
    assert_eq!(
        files_after, forward_files,
        "only the forward's file stays: {files_after:?}"
    );
    assert_eq!(files_after.len(), 1);
    assert!(
        owner_heard
            .as_deref()
            .is_ok_and(|event| event.contains("DIRECT_MESSAGE_CHANNEL_DELETE")),
        "{owner_heard:?}"
    );
    assert_eq!(again, StatusCode::NOT_FOUND);
    assert_eq!(owner_lists, Vec::new());
}

#[tokio::test]
async fn archives_are_each_persons_own_and_a_new_message_brings_them_back() {
    let (_directory, database) = migrated_database().await;
    let state = test_state(database.clone(), RegistrationMode::Open);
    let (owner, guest, conversation, owner_id, guest_id) =
        conversation_of_owner_and_guest(&state).await;
    let stranger = registered_token(&state, "stranger").await;
    post_message(
        &state,
        conversation,
        &owner,
        serde_json::json!({"content": "hi"}),
    )
    .await;
    let archive_path = format!("/api/v1/conversations/{conversation}/archive");
    let mut guest_events = {
        let (key, events) = state.events.register_session(guest_id, [7; 32], 8).unwrap();
        state.events.activate_session(key, &[]);
        events
    };
    let mut owner_events = {
        let (key, events) = state.events.register_session(owner_id, [8; 32], 8).unwrap();
        state.events.activate_session(key, &[]);
        events
    };

    let (archived, _) = send(&state, authorized("PUT", &archive_path, &guest, None)).await;
    let (archived_again, _) = send(&state, authorized("PUT", &archive_path, &guest, None)).await;
    let guest_heard = guest_events.try_recv().unwrap().payload_json.clone();
    let owner_heard_nothing = owner_events.try_recv().is_err();
    let guest_view = conversations_of(&state, guest_id).await;
    let owner_view = conversations_of(&state, owner_id).await;
    let (stranger_status, body) =
        send(&state, authorized("PUT", &archive_path, &stranger, None)).await;
    let stranger_error: ApiErrorBody = json(&body);
    post_message(
        &state,
        conversation,
        &owner,
        serde_json::json!({"content": "back"}),
    )
    .await;
    let after_message = conversations_of(&state, guest_id).await;
    send(&state, authorized("PUT", &archive_path, &guest, None)).await;
    let (unarchived, _) = send(&state, authorized("DELETE", &archive_path, &guest, None)).await;
    let after_unarchive = conversations_of(&state, guest_id).await;
    database.close().await;

    assert_eq!(archived, StatusCode::NO_CONTENT);
    assert_eq!(archived_again, StatusCode::NO_CONTENT, "idempotent");
    assert!(guest_heard.contains("DIRECT_MESSAGE_CHANNEL_UPDATE"));
    assert!(guest_heard.contains("\"is_archived\":true"));
    assert!(owner_heard_nothing, "the other person never hears of it");
    assert!(guest_view[0].is_archived);
    assert!(!owner_view[0].is_archived);
    assert_eq!(stranger_status, StatusCode::NOT_FOUND);
    assert_eq!(stranger_error.code, ApiErrorCode::NotFound);
    assert!(!after_message[0].is_archived, "a new message unarchives it");
    assert_eq!(unarchived, StatusCode::NO_CONTENT);
    assert!(!after_unarchive[0].is_archived);
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // One scenario: a group, its people and a guild channel.
async fn only_a_groups_owner_deletes_it_and_a_guild_channel_is_no_conversation() {
    use mellow_protocol::{SendFriendRequest, SetRelationshipKind};

    let (_directory, database) = migrated_database().await;
    let state = test_state(database.clone(), RegistrationMode::Open);
    let (owner, guest, _, _, guest_id) = conversation_of_owner_and_guest(&state).await;
    let (_, body) = send(&state, authorized("GET", "/api/v1/users/@me", &owner, None)).await;
    let owner_id = json::<mellow_protocol::CurrentUser>(&body).id;
    let cleo = registered_token(&state, "cleo").await;
    let (_, body) = send(&state, authorized("GET", "/api/v1/users/@me", &cleo, None)).await;
    let cleo_id = json::<mellow_protocol::CurrentUser>(&body).id;
    for (username, friend_id) in [("guest", guest_id), ("cleo", cleo_id)] {
        state
            .relationships
            .send_friend_request(
                owner_id,
                SendFriendRequest {
                    username: username.into(),
                    friend_code: None,
                },
                1,
            )
            .await
            .unwrap();
        state
            .relationships
            .set(friend_id, owner_id, SetRelationshipKind::Friend, 1)
            .await
            .unwrap();
    }
    let (_, body) = send(
        &state,
        authorized(
            "POST",
            "/api/v1/group-conversations",
            &owner,
            Some(serde_json::json!({"recipient_ids": [guest_id.to_string(), cleo_id.to_string()]})),
        ),
    )
    .await;
    let group: DirectMessageChannel = json(&body);
    let (_, body) = send(
        &state,
        authorized("GET", "/api/v1/users/@me/guilds", &owner, None),
    )
    .await;
    let guild_id = json::<Vec<mellow_protocol::GuildSummary>>(&body)[0].id;
    let (_, body) = send(
        &state,
        authorized("GET", &format!("/api/v1/guilds/{guild_id}"), &owner, None),
    )
    .await;
    let general = json::<mellow_protocol::Guild>(&body).channels[1].id;
    let delete = |path: String, token: &str| authorized("DELETE", &path, token, None);

    let (by_participant, body) = send(
        &state,
        delete(format!("/api/v1/conversations/{}", group.id), &guest),
    )
    .await;
    let participant_error: ApiErrorBody = json(&body);
    let (guild_channel, _) = send(
        &state,
        delete(format!("/api/v1/conversations/{general}"), &owner),
    )
    .await;
    // Someone who leaves takes their archive along.
    put(
        &state,
        &format!("/api/v1/conversations/{}/archive", group.id),
        &guest,
        None,
    )
    .await;
    send(
        &state,
        delete(
            format!(
                "/api/v1/group-conversations/{}/recipients/{guest_id}",
                group.id
            ),
            &guest,
        ),
    )
    .await;
    let archives_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM conversation_archives")
        .fetch_one(database.readers())
        .await
        .unwrap();
    let (by_owner, _) = send(
        &state,
        delete(format!("/api/v1/conversations/{}", group.id), &owner),
    )
    .await;
    state.attachments.wait_for_conversation_deletions().await;
    let cleo_lists = conversations_of(&state, cleo_id).await;
    let general_still_there = state
        .messages
        .list_messages(
            owner_id,
            general,
            mellow_protocol::MessageHistoryQuery::default(),
        )
        .await
        .is_ok();
    database.close().await;

    assert_eq!(by_participant, StatusCode::FORBIDDEN);
    assert_eq!(participant_error.code, ApiErrorCode::MissingPermissions);
    assert_eq!(guild_channel, StatusCode::NOT_FOUND);
    assert_eq!(archives_left, 0, "the archive left with its person");
    assert_eq!(by_owner, StatusCode::ACCEPTED);
    assert_eq!(cleo_lists, Vec::new(), "gone for everyone");
    assert!(general_still_there);
}

#[tokio::test]
async fn a_stranger_cannot_delete_two_others_conversation_nor_learn_it_exists() {
    let (_directory, database) = migrated_database().await;
    let state = test_state(database.clone(), RegistrationMode::Open);
    let (owner, _, conversation, owner_id, _) = conversation_of_owner_and_guest(&state).await;
    post_message(
        &state,
        conversation,
        &owner,
        serde_json::json!({"content": "ours"}),
    )
    .await;
    let stranger = registered_token(&state, "stranger").await;

    let (status, body) = send(
        &state,
        authorized(
            "DELETE",
            &format!("/api/v1/conversations/{conversation}"),
            &stranger,
            None,
        ),
    )
    .await;
    state.attachments.wait_for_conversation_deletions().await;
    let error: ApiErrorBody = json(&body);
    let still_there = conversations_of(&state, owner_id).await;
    database.close().await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error.code, ApiErrorCode::NotFound);
    assert_eq!(still_there.len(), 1, "the conversation is untouched");
}

#[tokio::test]
async fn a_second_request_during_a_deletion_is_accepted_without_starting_another() {
    let (_directory, database) = migrated_database().await;
    let state = test_state(database.clone(), RegistrationMode::Open);
    let (owner, guest, conversation, owner_id, _) = conversation_of_owner_and_guest(&state).await;
    post_message(
        &state,
        conversation,
        &owner,
        serde_json::json!({"content": "ours"}),
    )
    .await;
    // As if a first request's deletion were still running.
    let in_progress = state.attachments.hold_conversation_deletion(conversation);

    let (status, _) = send(
        &state,
        authorized(
            "DELETE",
            &format!("/api/v1/conversations/{conversation}"),
            &guest,
            None,
        ),
    )
    .await;
    let still_there = conversations_of(&state, owner_id).await;
    drop(in_progress);
    database.close().await;

    assert_eq!(status, StatusCode::ACCEPTED, "the same answer as the first");
    assert_eq!(still_there.len(), 1, "no second deletion started");
}
