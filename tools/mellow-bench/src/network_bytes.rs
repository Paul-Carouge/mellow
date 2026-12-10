//! `bytes`: what one client exchanges with the instance, counted on the wire (HTTP status line,
//! headers and body; every WebSocket byte both ways, upgrade included):
//! 1. a web client's start with a stored session (`web/src/main.ts`, `lib/client.svelte.ts`):
//!    `GET /users/@me`, the gateway (`HELLO`, `IDENTIFY`, `READY`), then for the first guild's
//!    first text channel `GET /gifs/settings`, `GET /guilds/{id}/members`, the latest history
//!    page and its read-state acknowledgement;
//! 2. the gateway frames one action of another member produces, per event type;
//! 3. a reconnection that resumes, against one that has to identify again.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context as _, Result};
use futures_util::StreamExt as _;
use mellow_protocol::ClientFrame;
use reqwest::Method;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message as WebSocketMessage;

use crate::gateway_client::{
    self, ByteCounters, GatewaySocket, PermessageDeflateEstimate, deflate_alone_bytes,
    dispatch_type, frame_operation, next_text, server_frame_header_bytes,
};
use crate::instance::{BROWSER_ACCEPT_ENCODING, HttpExchange, SeededInstance, UserClient};
use crate::seed::{percent_encoded, string_field, text_channel_ids};

#[derive(Debug, clap::Args)]
pub struct BytesArguments {
    #[arg(long, default_value = "bench-state.json")]
    pub state: PathBuf,
    /// The user whose start is counted (0: 28 guilds; 1: the main guild only).
    #[arg(long, default_value_t = 1)]
    pub user: usize,
    /// The member watching events, and the one acting.
    #[arg(long, default_value_t = 2)]
    pub observer: usize,
    #[arg(long, default_value_t = 3)]
    pub actor: usize,
    /// Times each action is repeated.
    #[arg(long, default_value_t = 8)]
    pub repeat: usize,
}

/// Between actions: keeps every per-user limit (10 messages, 20 reactions per 10 s) far away.
const PAUSE_BETWEEN_ACTIONS: Duration = Duration::from_millis(150);
const SETTLE_TIME: Duration = Duration::from_secs(1);
const MESSAGES_MISSED_WHILE_AWAY: usize = 5;

pub async fn run(arguments: BytesArguments) -> Result<()> {
    let instance = SeededInstance::load(&arguments.state)?;
    count_start(&instance, arguments.user).await?;
    count_events(
        &instance,
        arguments.observer,
        arguments.actor,
        arguments.repeat,
    )
    .await?;
    count_reconnections(&instance, arguments.actor, arguments.observer).await
}

async fn count_start(instance: &SeededInstance, user_index: usize) -> Result<()> {
    let client = UserClient::for_seeded_user(instance, user_index)?;
    println!("start of a web client with a stored session, user {user_index}");
    println!("  step                          request B   answer B (none)   answer B (browser)");
    let mut totals = [0_usize; 3];
    let (plain, browser) = both_encodings(&client, Method::GET, "users/@me", None).await?;
    add_rest_step(&mut totals, "GET /users/@me", &plain, &browser);

    let (ready_text, counters) = identify_counting(instance, user_index).await?;
    println!(
        "  {:<30} {:>9} {:>17} {:>13} (permessage-deflate: {} B)",
        "gateway upgrade+HELLO+READY",
        counters.sent(),
        counters.received(),
        counters.received(),
        deflate_alone_bytes(ready_text.as_bytes()),
    );
    totals[0] += counters.sent() as usize;
    totals[1] += counters.received() as usize;
    totals[2] += counters.received() as usize;

    let ready: Value = serde_json::from_str(&ready_text)?;
    let first_guild = &ready["d"]["guilds"][0];
    let guild_id = string_field(first_guild, "id")?;
    let channel_id = text_channel_ids(first_guild)?
        .into_iter()
        .next()
        .context("the first guild has no text channel")?;
    let (plain, browser) = both_encodings(&client, Method::GET, "gifs/settings", None).await?;
    add_rest_step(&mut totals, "GET /gifs/settings", &plain, &browser);
    let members_path = format!("guilds/{guild_id}/members");
    let (plain, browser) = both_encodings(&client, Method::GET, &members_path, None).await?;
    add_rest_step(&mut totals, "GET /guilds/{id}/members", &plain, &browser);
    let history_path = format!("channels/{channel_id}/messages?limit=50");
    let (plain, browser) = both_encodings(&client, Method::GET, &history_path, None).await?;
    add_rest_step(&mut totals, "GET /channels/{id}/messages", &plain, &browser);
    let page: Vec<Value> = plain.json()?;
    if let Some(newest) = page.last() {
        let acknowledgement = json!({"last_read_message_id": string_field(newest, "id")?});
        let path = format!("channels/{channel_id}/read-state");
        let (plain, browser) =
            both_encodings(&client, Method::PUT, &path, Some(&acknowledgement)).await?;
        add_rest_step(
            &mut totals,
            "PUT /channels/{id}/read-state",
            &plain,
            &browser,
        );
    }
    println!(
        "  {:<30} {:>9} {:>17} {:>13}",
        "total", totals[0], totals[1], totals[2]
    );
    Ok(())
}

/// Prints one REST step of the start and adds it to the request, plain and browser totals.
fn add_rest_step(
    totals: &mut [usize; 3],
    label: &str,
    plain: &HttpExchange,
    browser: &HttpExchange,
) {
    println!(
        "  {label:<30} {:>9} {:>17} {:>13} {}",
        browser.request_wire_bytes,
        plain.response_wire_bytes,
        browser.response_wire_bytes,
        browser.content_encoding.as_deref().unwrap_or("identity"),
    );
    totals[0] += browser.request_wire_bytes;
    totals[1] += plain.response_wire_bytes;
    totals[2] += browser.response_wire_bytes;
}

/// The same request without `Accept-Encoding` (desktop) and with a browser's.
async fn both_encodings(
    client: &UserClient,
    method: Method,
    path: &str,
    body: Option<&Value>,
) -> Result<(HttpExchange, HttpExchange)> {
    let plain = client.exchange(method.clone(), path, body, None).await?;
    let browser = client
        .exchange(method, path, body, Some(BROWSER_ACCEPT_ENCODING))
        .await?;
    Ok((plain, browser))
}

async fn identify_counting(
    instance: &SeededInstance,
    user_index: usize,
) -> Result<(String, Arc<ByteCounters>)> {
    let (socket, counters, ready_text) = identified_socket(instance, user_index).await?;
    drop(socket);
    Ok((ready_text, counters))
}

async fn identified_socket(
    instance: &SeededInstance,
    user_index: usize,
) -> Result<(GatewaySocket, Arc<ByteCounters>, String)> {
    let (mut socket, counters) =
        gateway_client::open(instance.socket_address()?, user_index).await?;
    let token = instance.user(user_index)?.token.clone();
    let ready_text = gateway_client::hello_then_ready(&mut socket, &token).await?;
    Ok((socket, counters, ready_text))
}

/// Frames a socket received until told to stop, in order.
async fn collect_frames(
    mut socket: GatewaySocket,
    is_running: Arc<AtomicBool>,
) -> Result<(GatewaySocket, Vec<String>)> {
    let mut frames = Vec::new();
    let mut stop_check = tokio::time::interval(Duration::from_millis(50));
    loop {
        tokio::select! {
            message = socket.next() => {
                let message = message.context("gateway closed")??;
                if let WebSocketMessage::Text(text) = message {
                    frames.push(text.as_str().to_owned());
                }
            }
            _ = stop_check.tick() => {
                if !is_running.load(Ordering::Relaxed) {
                    return Ok((socket, frames));
                }
            }
        }
    }
}

#[derive(Debug, Default)]
struct FrameSizes {
    count: usize,
    payload_bytes: usize,
    wire_bytes: usize,
    deflate_shared_window_bytes: usize,
    deflate_alone_bytes: usize,
}

fn print_frame_sizes(receiver: &str, frames: &[String]) {
    let mut by_type: BTreeMap<String, FrameSizes> = BTreeMap::new();
    let mut shared_window = PermessageDeflateEstimate::default();
    for frame in frames {
        let name = dispatch_type(frame)
            .or_else(|| frame_operation(frame))
            .unwrap_or("?")
            .to_owned();
        let sizes = by_type.entry(name).or_default();
        sizes.count += 1;
        sizes.payload_bytes += frame.len();
        sizes.wire_bytes += frame.len() + server_frame_header_bytes(frame.len());
        sizes.deflate_shared_window_bytes += shared_window.next_message_bytes(frame.as_bytes());
        sizes.deflate_alone_bytes += deflate_alone_bytes(frame.as_bytes());
    }
    println!("  received by the {receiver}: type, count, then bytes per frame");
    println!("    type                         n   payload  wire  deflate(window)  deflate(alone)");
    for (name, sizes) in by_type {
        let per_frame = |total: usize| total as f64 / sizes.count as f64;
        println!(
            "    {name:<26} {:>3} {:>9.0} {:>5.0} {:>16.0} {:>15.0}",
            sizes.count,
            per_frame(sizes.payload_bytes),
            per_frame(sizes.wire_bytes),
            per_frame(sizes.deflate_shared_window_bytes),
            per_frame(sizes.deflate_alone_bytes),
        );
    }
}

/// What the actor does after each message: typing, presence, a reaction added then removed, and
/// its read state.
fn actions_after_a_message(
    iteration: usize,
    channel_id: &str,
    message_id: &str,
) -> [(&'static str, Method, String, Option<Value>); 5] {
    let reaction_path = format!(
        "channels/{channel_id}/messages/{message_id}/reactions/{}/@me",
        percent_encoded("👍")
    );
    [
        (
            "POST typing",
            Method::POST,
            format!("channels/{channel_id}/typing"),
            None,
        ),
        (
            "PUT presence",
            Method::PUT,
            "users/@me/presence".to_owned(),
            Some(json!({"status": if iteration.is_multiple_of(2) { "idle" } else { "online" }})),
        ),
        ("PUT reaction", Method::PUT, reaction_path.clone(), None),
        ("DELETE reaction", Method::DELETE, reaction_path, None),
        (
            "PUT read-state",
            Method::PUT,
            format!("channels/{channel_id}/read-state"),
            Some(json!({"last_read_message_id": message_id})),
        ),
    ]
}

/// One member acts (message, typing, presence, reaction, read state, heartbeat) while another
/// watches; both sockets' frames are grouped by event type.
async fn count_events(
    instance: &SeededInstance,
    observer_index: usize,
    actor_index: usize,
    repeat: usize,
) -> Result<()> {
    let (observer_socket, _, _) = identified_socket(instance, observer_index).await?;
    let (mut actor_socket, _, _) = identified_socket(instance, actor_index).await?;
    let is_running = Arc::new(AtomicBool::new(true));
    let observer = tokio::spawn(collect_frames(observer_socket, is_running.clone()));
    let actor = UserClient::for_seeded_user(instance, actor_index)?;
    let channel_id = &instance.main_channel_ids[0];
    let mut request_bytes: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new();
    let mut note = |label: &'static str, exchange: &HttpExchange| {
        let entry = request_bytes.entry(label).or_default();
        entry.0 += 1;
        entry.1 += exchange.request_wire_bytes;
        entry.2 += exchange.response_wire_bytes;
    };
    let mut actor_frames = Vec::new();
    for iteration in 0..repeat {
        let sent = actor
            .exchange(
                Method::POST,
                &format!("channels/{channel_id}/messages"),
                Some(&json!({
                    "content": format!("bytes probe {iteration}: see you soon after the update"),
                    "reply_to_id": null,
                    "nonce": format!("probe-{iteration}"),
                })),
                Some(BROWSER_ACCEPT_ENCODING),
            )
            .await?;
        note("POST message", &sent);
        let message_id = string_field(&sent.json::<Value>()?, "id")?;
        for (label, method, path, body) in
            actions_after_a_message(iteration, channel_id, &message_id)
        {
            tokio::time::sleep(PAUSE_BETWEEN_ACTIONS).await;
            let exchange = actor
                .exchange(method, &path, body.as_ref(), Some(BROWSER_ACCEPT_ENCODING))
                .await?;
            anyhow::ensure!(
                exchange.status.is_success(),
                "{label} refused: HTTP {}",
                exchange.status
            );
            note(label, &exchange);
        }
        let heartbeat_bytes =
            gateway_client::send_frame(&mut actor_socket, &ClientFrame::Heartbeat).await?;
        // The actor's frames so far (its own echoes, the heartbeat's answer).
        while let Ok(Some(message)) =
            tokio::time::timeout(PAUSE_BETWEEN_ACTIONS, actor_socket.next()).await
        {
            if let WebSocketMessage::Text(text) = message? {
                actor_frames.push(text.as_str().to_owned());
            }
        }
        if iteration == 0 {
            // A client frame adds 6 header bytes (2, plus the 4-byte mask) below 126 bytes.
            println!("events: client heartbeat {heartbeat_bytes} B (+6 header)");
        }
    }
    tokio::time::sleep(SETTLE_TIME).await;
    is_running.store(false, Ordering::Relaxed);
    let (_, observer_frames) = observer.await??;
    println!("  actor's requests (browser Accept-Encoding): n, request B, answer B per request");
    for (label, (count, sent, received)) in request_bytes {
        println!(
            "    {label:<18} {count:>3} {:>6.0} {:>6.0}",
            sent as f64 / count as f64,
            received as f64 / count as f64
        );
    }
    print_frame_sizes("observer (another member online)", &observer_frames);
    print_frame_sizes("actor's own session", &actor_frames);
    Ok(())
}

/// Bytes of a reconnection that resumes (missed dispatches replayed) against one that cannot
/// (new `READY`, then the open channel's history and the member list fetched again).
async fn count_reconnections(
    instance: &SeededInstance,
    user_index: usize,
    sender_index: usize,
) -> Result<()> {
    let (mut socket, _, ready_text) = identified_socket(instance, user_index).await?;
    let session_id = string_field(
        &serde_json::from_str::<Value>(&ready_text)?["d"],
        "session_id",
    )?;
    let sender = UserClient::for_seeded_user(instance, sender_index)?;
    let channel_id = &instance.main_channel_ids[1];
    let probe = sender
        .exchange(
            Method::POST,
            &format!("channels/{channel_id}/messages"),
            Some(&json!({"content": "before the drop", "reply_to_id": null, "nonce": null})),
            None,
        )
        .await?;
    anyhow::ensure!(
        probe.status.is_success(),
        "send refused: HTTP {}",
        probe.status
    );
    let mut last_sequence = 0;
    while last_sequence == 0 {
        let text = next_text(&mut socket).await?;
        if frame_operation(&text) == Some("dispatch") {
            let frame: Value = serde_json::from_str(&text)?;
            last_sequence = frame["s"].as_u64().unwrap_or(0);
        }
    }
    // Dropped without a close frame, as a network change does.
    drop(socket);
    tokio::time::sleep(Duration::from_millis(500)).await;
    for missed in 0..MESSAGES_MISSED_WHILE_AWAY {
        let answer = sender
            .exchange(
                Method::POST,
                &format!("channels/{channel_id}/messages"),
                Some(&json!({
                    "content": format!("while away {missed}: the map looks great"),
                    "reply_to_id": null,
                    "nonce": null,
                })),
                None,
            )
            .await?;
        anyhow::ensure!(
            answer.status.is_success(),
            "send refused: HTTP {}",
            answer.status
        );
        tokio::time::sleep(PAUSE_BETWEEN_ACTIONS).await;
    }
    let (mut resumed, counters) =
        gateway_client::open(instance.socket_address()?, user_index).await?;
    next_text(&mut resumed).await?;
    gateway_client::send_frame(
        &mut resumed,
        &ClientFrame::Resume {
            token: instance.user(user_index)?.token.clone(),
            session_id,
            last_sequence,
        },
    )
    .await?;
    let mut replayed = 0;
    loop {
        let text = next_text(&mut resumed).await?;
        match frame_operation(&text) {
            Some("resumed") => break,
            Some("invalid_session") => anyhow::bail!("resume refused"),
            Some("dispatch") => replayed += 1,
            _ => {}
        }
    }
    println!(
        "reconnection of user {user_index} after missing {MESSAGES_MISSED_WHILE_AWAY} messages"
    );
    println!(
        "  resume: sent {} B, received {} B ({replayed} dispatches replayed), no REST call",
        counters.sent(),
        counters.received()
    );
    drop(resumed);
    count_identify_again(instance, user_index, channel_id).await
}

/// A reconnection that cannot resume: a new `READY`, then the member list and the open channel's
/// history fetched again (`applyReady` in the web client).
async fn count_identify_again(
    instance: &SeededInstance,
    user_index: usize,
    channel_id: &str,
) -> Result<()> {
    let (ready_text, counters) = identify_counting(instance, user_index).await?;
    let ready: Value = serde_json::from_str(&ready_text)?;
    let first_guild = &ready["d"]["guilds"][0];
    let guild_id = string_field(first_guild, "id")?;
    let client = UserClient::for_seeded_user(instance, user_index)?;
    let (members_plain, members_browser) = both_encodings(
        &client,
        Method::GET,
        &format!("guilds/{guild_id}/members"),
        None,
    )
    .await?;
    let (history_plain, history_browser) = both_encodings(
        &client,
        Method::GET,
        &format!("channels/{channel_id}/messages?limit=50"),
        None,
    )
    .await?;
    println!(
        "  identify again: gateway sent {} B, received {} B; then members {} B ({} B gzip) and history {} B ({} B gzip)",
        counters.sent(),
        counters.received(),
        members_plain.response_wire_bytes,
        members_browser.response_wire_bytes,
        history_plain.response_wire_bytes,
        history_browser.response_wire_bytes,
    );
    Ok(())
}
