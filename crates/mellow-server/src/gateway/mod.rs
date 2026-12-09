//! `GET /gateway?v=1`: the real-time WebSocket (ARCHITECTURE.md §4.8).

mod session;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::extract::ws::{
    CloseFrame, Message as WebSocketMessage, WebSocket, WebSocketUpgrade, close_code,
};
use axum::extract::{ConnectInfo, State};
use axum::http::HeaderMap;
use axum::response::Response;
use mellow_protocol::{
    ChannelKind, ClientFrame, CurrentUser, GATEWAY_VERSION, Guild, Hello, Ready, RelationshipKind,
    ServerFrame, Snowflake, VoiceJoinRefusal, VoiceState,
};
use serde::Deserialize;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};
use tokio::time::Instant;
use zeroize::Zeroizing;

use crate::domain::clock::now_unix_milliseconds;
use crate::domain::guilds::GuildError;
use crate::domain::session_token::session_token_sha256;
use crate::events::SessionKey;
use crate::http::AppState;
use crate::http::api_error::{ApiError, ApiQuery};
use crate::http::authentication::{is_from_this_origin, session_cookie};
use crate::http::client_address::client_address_key;
use crate::http::rate_limit::{
    GATEWAY_CONNECTIONS_PER_ADDRESS, VOICE_JOINS_PER_USER, VOICE_SOUND_REQUESTS_PER_USER,
    VOICE_STATE_CHANGES_PER_USER, VOICE_VIDEO_WATCH_CHANGES_PER_USER,
};
use crate::voice::{SelfVoiceState, VideoSource, VoiceJoinRequest};
use session::{
    FrameText, OUTGOING_QUEUE_FRAMES, SessionCommand, SessionEnd, SessionTask, frame_text,
};

const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);
/// A client is dropped after missing this long without a heartbeat (one and a half intervals).
const HEARTBEAT_DEADLINE: Duration = Duration::from_secs(45);
/// Heartbeats faster than this are acknowledged without touching the database again.
const MINIMUM_INTERVAL_BETWEEN_REVALIDATIONS: Duration = Duration::from_secs(15);
const IDENTIFY_TIMEOUT: Duration = Duration::from_secs(10);
/// A write that cannot be flushed in this time means the client stopped reading: drop it, so a
/// non-reading peer cannot pin a task and its queue forever.
const SOCKET_WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// The largest frame the server sends: in practice a `READY`, about 180 B per visible channel and
/// 70 B per online member of a shared guild. Online members are at most the 10 000 connections
/// (0.7 MB) and a heavy account sees about 100 guilds of 50 channels (0.9 MB), so a realistic worst
/// `READY` is about 2 MB; this leaves four times that, and matches what the desktop client accepts
/// (`MAXIMUM_GATEWAY_MESSAGE_BYTES` in `mellow-client-core`). Each send waits for its flush, so a
/// socket buffers one frame at a time: the backlog stays bounded by the session queue.
const MAXIMUM_SERVER_FRAME_BYTES: usize = 8 * 1024 * 1024;
/// Room for the frame's header and the control frames (pongs) tungstenite queues itself.
const WRITE_BUFFER_SLACK_BYTES: usize = 1024;
/// tungstenite never shrinks a socket's output buffer, so each socket keeps the capacity of the
/// largest frame it sent until it closes. Up to this much per socket (the former write limit) is
/// not counted; beyond it, see `MAXIMUM_RETAINED_LARGE_FRAME_BYTES`.
const FRAME_BYTES_WITHOUT_BUDGET: usize = 256 * 1024;
/// Output buffer kept by all sockets together beyond `FRAME_BYTES_WITHOUT_BUDGET` each. Without a
/// bound, a hundred accounts with ten sessions and a 4 MB `READY` each would pin 4 GB while only
/// exchanging heartbeats. A socket that needs more than what is left is closed with 1013 (try
/// again later), and clients reconnect with backoff.
const MAXIMUM_RETAINED_LARGE_FRAME_BYTES: usize = 512 * 1024 * 1024;
/// The part of `MAXIMUM_RETAINED_LARGE_FRAME_BYTES` all the sockets of one user may hold together,
/// so a few accounts in many large servers cannot take the whole budget (enough for ten sessions
/// with a `READY` of about 1.8 MB each).
const MAXIMUM_RETAINED_LARGE_FRAME_BYTES_PER_USER: usize = 16 * 1024 * 1024;
/// The largest header tungstenite puts before a frame (an 8-byte length and a masking key).
const MAXIMUM_FRAME_HEADER_BYTES: usize = 14;
/// tungstenite zero-fills its whole read buffer before each read, so its default of 128 KiB stayed
/// resident for every connection. Client frames are small (heartbeats; 4 KB before identify), and
/// larger ones (a voice offer) still arrive, over several reads.
const READ_BUFFER_BYTES: usize = 8 * 1024;
/// Before `identify`, a client sends only `identify` or `resume`: anything bigger is abuse.
const MAXIMUM_FRAME_BYTES_BEFORE_IDENTIFY: usize = 4_096;
/// Once identified, `voice_join` is the largest frame: its offer of at most
/// `MAXIMUM_VOICE_OFFER_BYTES` escaped in JSON (each `\r\n` takes four bytes, about 6 % more for a
/// real offer) plus the envelope. About one and a half times a real Chromium offer with video
/// (36 kB in JSON, ADR-0035).
const MAXIMUM_CLIENT_FRAME_BYTES: usize = 52 * 1024;
const MAXIMUM_SESSIONS_PER_USER: usize = 10;
/// Upper bound on simultaneous `WebSocket` connections, authenticated or not (file descriptors, tasks).
const MAXIMUM_GATEWAY_CONNECTIONS: usize = 10_000;
const SESSION_COMMAND_QUEUE_CAPACITY: usize = 8;
const SESSION_ID_RANDOM_BYTES: usize = 16;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GatewayQuery {
    v: u32,
}

/// What a reconnecting client needs to resume its session.
#[derive(Debug, Clone)]
struct ResumableSession {
    user_id: Snowflake,
    hub_key: SessionKey,
    commands: mpsc::Sender<SessionCommand>,
}

/// Live sessions by id, so a reconnecting client can resume, and the connection and memory
/// budgets.
#[derive(Debug)]
pub(crate) struct SessionRegistry {
    sessions: Mutex<HashMap<String, ResumableSession>>,
    next_attachment_id: AtomicU64,
    connection_permits: Arc<Semaphore>,
    /// One permit per byte of `MAXIMUM_RETAINED_LARGE_FRAME_BYTES`.
    retained_large_frame_bytes: Arc<Semaphore>,
    /// Bytes of `retained_large_frame_bytes` each user's sockets hold; no entry once they hold none.
    retained_large_frame_bytes_by_user: Mutex<HashMap<Snowflake, usize>>,
    maximum_retained_large_frame_bytes_per_user: usize,
}

impl Default for SessionRegistry {
    fn default() -> Self {
        Self::with_retained_large_frame_budgets(
            MAXIMUM_RETAINED_LARGE_FRAME_BYTES,
            MAXIMUM_RETAINED_LARGE_FRAME_BYTES_PER_USER,
        )
    }
}

impl SessionRegistry {
    fn with_retained_large_frame_budgets(total_bytes: usize, bytes_per_user: usize) -> Self {
        Self {
            sessions: Mutex::default(),
            next_attachment_id: AtomicU64::default(),
            connection_permits: Arc::new(Semaphore::new(MAXIMUM_GATEWAY_CONNECTIONS)),
            retained_large_frame_bytes: Arc::new(Semaphore::new(total_bytes)),
            retained_large_frame_bytes_by_user: Mutex::default(),
            maximum_retained_large_frame_bytes_per_user: bytes_per_user,
        }
    }

    fn retained_large_frame_bytes_by_user(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<Snowflake, usize>> {
        self.retained_large_frame_bytes_by_user
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn sessions(&self) -> std::sync::MutexGuard<'_, HashMap<String, ResumableSession>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn next_attachment_id(&self) -> u64 {
        self.next_attachment_id.fetch_add(1, Ordering::Relaxed)
    }
}

pub(crate) async fn upgrade(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    ApiQuery(query): ApiQuery<GatewayQuery>,
    upgrade: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    if query.v != GATEWAY_VERSION {
        return Err(ApiError::validation(format!(
            "unsupported gateway version {}; this server speaks v={GATEWAY_VERSION}",
            query.v
        )));
    }
    // A page of another site must not open a gateway with this instance's session cookie (CSWSH).
    if !is_from_this_origin(&headers) {
        return Err(ApiError::unauthorized());
    }
    // The web client identifies with an empty token: its session is this cookie (ADR-0019).
    let cookie_token = session_cookie(&headers).map(|token| Zeroizing::new(token.to_owned()));
    let address = client_address_key(peer, &headers, &state.trusted_proxy_networks);
    // Where the client reached the instance: the voice candidate when no public address is set.
    // Checked by the voice service before any use, and never logged.
    let host_header = headers
        .get(axum::http::header::HOST)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    if !state.gateway_rate_limiter.record_event(
        &format!("gateway:{address}"),
        GATEWAY_CONNECTIONS_PER_ADDRESS,
        std::time::Instant::now(),
    ) {
        return Err(ApiError::rate_limited());
    }
    let Ok(permit) = state
        .gateway_sessions
        .connection_permits
        .clone()
        .try_acquire_owned()
    else {
        return Err(ApiError::server_busy());
    };
    Ok(upgrade
        .read_buffer_size(READ_BUFFER_BYTES)
        .max_message_size(MAXIMUM_CLIENT_FRAME_BYTES)
        .max_frame_size(MAXIMUM_CLIENT_FRAME_BYTES)
        .max_write_buffer_size(MAXIMUM_SERVER_FRAME_BYTES + WRITE_BUFFER_SLACK_BYTES)
        .on_upgrade(move |socket| run_connection(socket, state, permit, cookie_token, host_header)))
}

/// A client's WebSocket and what its output buffer keeps of the retained frame budgets.
struct GatewaySocket {
    socket: WebSocket,
    retained: RetainedFrameBytes,
}

impl GatewaySocket {
    fn new(socket: WebSocket, registry: Arc<SessionRegistry>) -> Self {
        Self {
            socket,
            retained: RetainedFrameBytes::new(registry),
        }
    }
}

/// What one socket's output buffer keeps beyond `FRAME_BYTES_WITHOUT_BUDGET`, counted against the
/// instance's and its user's budgets until the socket closes.
struct RetainedFrameBytes {
    registry: Arc<SessionRegistry>,
    /// Known once the client is authenticated: only then can a frame be large.
    user_id: Option<Snowflake>,
    /// The capacity of tungstenite's output buffer, grown as `Vec::reserve` grows it.
    modeled_capacity: usize,
    held_bytes: usize,
    held_permit: Option<OwnedSemaphorePermit>,
}

impl RetainedFrameBytes {
    fn new(registry: Arc<SessionRegistry>) -> Self {
        Self {
            registry,
            user_id: None,
            modeled_capacity: 0,
            held_bytes: 0,
            held_permit: None,
        }
    }

    fn attribute_to(&mut self, user_id: Snowflake) {
        self.user_id = Some(user_id);
    }

    /// Takes from the budgets what sending a frame of `frame_bytes` adds to the output buffer;
    /// `false` when either budget cannot cover it.
    fn cover_frame(&mut self, frame_bytes: usize) -> bool {
        // tungstenite reserves the whole frame in its emptied buffer: `Vec::reserve` then grows
        // the capacity to at least twice what it was.
        let needed_capacity = frame_bytes.saturating_add(MAXIMUM_FRAME_HEADER_BYTES);
        if needed_capacity <= self.modeled_capacity {
            return true;
        }
        let capacity = needed_capacity.max(self.modeled_capacity.saturating_mul(2));
        let missing_bytes = capacity
            .saturating_sub(FRAME_BYTES_WITHOUT_BUDGET)
            .saturating_sub(self.held_bytes);
        if missing_bytes > 0 {
            let Some(user_id) = self.user_id else {
                return false;
            };
            let Ok(missing_permits) = u32::try_from(missing_bytes) else {
                return false;
            };
            let mut bytes_by_user = self.registry.retained_large_frame_bytes_by_user();
            let user_bytes = bytes_by_user.get(&user_id).copied().unwrap_or_default();
            if user_bytes + missing_bytes
                > self.registry.maximum_retained_large_frame_bytes_per_user
            {
                return false;
            }
            let Ok(permit) = self
                .registry
                .retained_large_frame_bytes
                .clone()
                .try_acquire_many_owned(missing_permits)
            else {
                return false;
            };
            bytes_by_user.insert(user_id, user_bytes + missing_bytes);
            match &mut self.held_permit {
                Some(held) => held.merge(permit),
                None => self.held_permit = Some(permit),
            }
            self.held_bytes += missing_bytes;
        }
        self.modeled_capacity = capacity;
        true
    }
}

impl Drop for RetainedFrameBytes {
    fn drop(&mut self) {
        let Some(user_id) = self.user_id.filter(|_| self.held_bytes > 0) else {
            return;
        };
        let mut bytes_by_user = self.registry.retained_large_frame_bytes_by_user();
        if let std::collections::hash_map::Entry::Occupied(mut entry) = bytes_by_user.entry(user_id)
        {
            let left = entry.get().saturating_sub(self.held_bytes);
            if left == 0 {
                entry.remove();
            } else {
                *entry.get_mut() = left;
            }
        }
    }
}

/// Every write goes through here: it fails rather than wait on a client that stopped reading.
async fn send_text(socket: &mut GatewaySocket, text: FrameText) -> bool {
    if text.len() > MAXIMUM_SERVER_FRAME_BYTES {
        // The socket would refuse it anyway; say so, or the client loops on `invalid_session`.
        tracing::warn!(
            frame_bytes = text.len(),
            maximum_bytes = MAXIMUM_SERVER_FRAME_BYTES,
            "gateway frame over the size limit was not sent"
        );
        return false;
    }
    if !socket.retained.cover_frame(text.len()) {
        tracing::warn!(
            frame_bytes = text.len(),
            user_id = socket.retained.user_id.map(Snowflake::raw),
            "gateway memory budget for large frames spent (instance or user): the connection is closed as busy"
        );
        let busy = CloseFrame {
            code: close_code::AGAIN,
            reason: "server_busy".into(),
        };
        let _ = tokio::time::timeout(
            SOCKET_WRITE_TIMEOUT,
            socket.socket.send(WebSocketMessage::Close(Some(busy))),
        )
        .await;
        return false;
    }
    matches!(
        tokio::time::timeout(
            SOCKET_WRITE_TIMEOUT,
            socket.socket.send(WebSocketMessage::Text(text))
        )
        .await,
        Ok(Ok(()))
    )
}

async fn send_frame(socket: &mut GatewaySocket, frame: &ServerFrame) -> bool {
    match frame_text(frame) {
        Some(text) => send_text(socket, text).await,
        None => false,
    }
}

async fn close(mut socket: GatewaySocket) {
    let _ = tokio::time::timeout(
        SOCKET_WRITE_TIMEOUT,
        socket.socket.send(WebSocketMessage::Close(None)),
    )
    .await;
}

/// The next client frame, or `None` on close, error, binary data, malformed JSON or a text larger
/// than `maximum_bytes` (the socket itself accepts `MAXIMUM_CLIENT_FRAME_BYTES`).
async fn next_client_frame(
    socket: &mut GatewaySocket,
    maximum_bytes: usize,
) -> Option<ClientFrame> {
    loop {
        match socket.socket.recv().await? {
            Ok(WebSocketMessage::Text(text)) => {
                return (text.len() <= maximum_bytes)
                    .then(|| serde_json::from_str(&text).ok())
                    .flatten();
            }
            Ok(WebSocketMessage::Ping(_) | WebSocketMessage::Pong(_)) => {}
            Ok(WebSocketMessage::Binary(_) | WebSocketMessage::Close(_)) | Err(_) => return None,
        }
    }
}

async fn refuse(mut socket: GatewaySocket) {
    send_frame(&mut socket, &ServerFrame::InvalidSession).await;
    close(socket).await;
}

/// Holds one of the `MAXIMUM_GATEWAY_CONNECTIONS` permits for its whole life.
async fn run_connection(
    socket: WebSocket,
    state: AppState,
    _permit: OwnedSemaphorePermit,
    cookie_token: Option<Zeroizing<String>>,
    host_header: Option<String>,
) {
    let mut socket = GatewaySocket::new(socket, state.gateway_sessions.clone());
    let session_token = |token: String| match cookie_token.as_ref() {
        Some(cookie_token) if token.is_empty() => cookie_token.clone(),
        _ => Zeroizing::new(token),
    };
    let hello = ServerFrame::Hello {
        d: Hello {
            heartbeat_interval_milliseconds: u64::try_from(HEARTBEAT_INTERVAL.as_millis())
                .unwrap_or(u64::MAX),
        },
    };
    if !send_frame(&mut socket, &hello).await {
        return;
    }
    let first_frame = tokio::time::timeout(
        IDENTIFY_TIMEOUT,
        next_client_frame(&mut socket, MAXIMUM_FRAME_BYTES_BEFORE_IDENTIFY),
    )
    .await;
    let (token, user, commands, hub_key, after_sequence, is_resume) = match first_frame {
        Ok(Some(ClientFrame::Identify { token })) => {
            let token = session_token(token);
            let Some((user, commands, hub_key)) = identify(&mut socket, &state, &token).await
            else {
                return refuse(socket).await;
            };
            (token, user, commands, hub_key, 0, false)
        }
        Ok(Some(ClientFrame::Resume {
            token,
            session_id,
            last_sequence,
        })) => {
            let token = session_token(token);
            let Ok(user) = state
                .accounts
                .authenticate(&token, now_unix_milliseconds())
                .await
            else {
                return refuse(socket).await;
            };
            let resumable = state.gateway_sessions.sessions().get(&session_id).cloned();
            match resumable {
                Some(resumable) if resumable.user_id == user.id => (
                    token,
                    user,
                    resumable.commands,
                    resumable.hub_key,
                    last_sequence,
                    true,
                ),
                _ => return refuse(socket).await,
            }
        }
        _ => return refuse(socket).await,
    };

    // A resumed socket replays dispatches: count them against the user too.
    socket.retained.attribute_to(user.id);
    let attachment_id = state.gateway_sessions.next_attachment_id();
    let (outgoing, outgoing_frames) = mpsc::channel(OUTGOING_QUEUE_FRAMES);
    let (reply, answer) = oneshot::channel();
    let attach = SessionCommand::Attach {
        attachment_id,
        outgoing,
        after_sequence,
        is_resume,
        reply,
    };
    if commands.send(attach).await.is_err() || !matches!(answer.await, Ok(Ok(()))) {
        return refuse(socket).await;
    }
    let attached = AttachedSession {
        token: &token,
        user: &user,
        hub_key,
        host_header,
    };
    run_attached(socket, &state, &attached, outgoing_frames).await;
    let _ = commands
        .send(SessionCommand::Detach { attachment_id })
        .await;
}

/// Authenticates, starts a session and sends `Ready`. Returns `None` to refuse the client.
async fn identify(
    socket: &mut GatewaySocket,
    state: &AppState,
    token: &str,
) -> Option<(CurrentUser, mpsc::Sender<SessionCommand>, SessionKey)> {
    let user = state
        .accounts
        .authenticate(token, now_unix_milliseconds())
        .await
        .ok()?;
    let token_sha256 = session_token_sha256(token)?;
    // Registered (atomically against the per-user cap) before reading the guilds, so a guild
    // joined meanwhile is subscribed by `subscribe_user_to_guild` and nothing published after
    // this point is lost: it waits in the session's replay buffer until the socket attaches.
    let (hub_key, events) = state
        .events
        .register_session(user.id, token_sha256, MAXIMUM_SESSIONS_PER_USER)
        .ok()?;
    // A logout or password change committed between the check above and the registration found no
    // hub session to cut: check the token again now that this one is registered.
    let Ok(user) = state
        .accounts
        .authenticate(token, now_unix_milliseconds())
        .await
    else {
        state.events.unregister_session(hub_key);
        return None;
    };
    if let Err(error) = state.accounts.load_presence_into_events(user.id).await {
        tracing::warn!(%error, "gateway identify: cannot read the presence");
        state.events.unregister_session(hub_key);
        return None;
    }
    // Before activation, which announces the user to their friends too (ADR-0025); ordered
    // against relationship changes, so a friendship ended meanwhile is not restored.
    match state.relationships.load_friends_into_events(user.id).await {
        Ok(()) => {}
        Err(error) => {
            tracing::warn!(%error, "gateway identify: cannot list friends");
            state.events.unregister_session(hub_key);
            return None;
        }
    }
    let guild_ids = match state.guilds.list_my_guilds(user.id).await {
        Ok(guilds) => guilds.iter().map(|guild| guild.id).collect::<Vec<_>>(),
        Err(error) => {
            tracing::warn!(%error, "gateway identify: cannot list guilds");
            state.events.unregister_session(hub_key);
            return None;
        }
    };
    state.events.activate_session(hub_key, &guild_ids);
    // A removal (leave, kick, ban) committed between the read above and the subscription found
    // nothing to unsubscribe: read again, so a guild the user is no longer in stays silent.
    let current_guild_ids: HashSet<Snowflake> = match state.guilds.list_my_guilds(user.id).await {
        Ok(guilds) => guilds.iter().map(|guild| guild.id).collect(),
        Err(error) => {
            tracing::warn!(%error, "gateway identify: cannot list guilds");
            state.events.unregister_session(hub_key);
            return None;
        }
    };
    for removed_guild_id in guild_ids
        .iter()
        .filter(|guild_id| !current_guild_ids.contains(guild_id))
    {
        state
            .events
            .unsubscribe_user_from_guild(user.id, *removed_guild_id);
    }
    let Some(session_id) = generate_session_id() else {
        state.events.unregister_session(hub_key);
        return None;
    };
    let (commands_sender, commands) = mpsc::channel(SESSION_COMMAND_QUEUE_CAPACITY);
    state.gateway_sessions.sessions().insert(
        session_id.clone(),
        ResumableSession {
            user_id: user.id,
            hub_key,
            commands: commands_sender.clone(),
        },
    );
    tokio::spawn(run_session(
        state.clone(),
        session_id.clone(),
        hub_key,
        SessionTask {
            events,
            commands,
            hub: state.events.clone(),
            hub_key,
        },
    ));

    let build_started = Instant::now();
    let ready = build_ready(state, &user, session_id.clone(), &guild_ids).await;
    tracing::debug!(
        guild_reads = guild_ids.len(),
        elapsed_microseconds = build_started.elapsed().as_micros(),
        "gateway identify: ready built"
    );
    let Some(ready) = ready else {
        // Dropping the registry's sender (and ours) ends the session task at once.
        state.gateway_sessions.sessions().remove(&session_id);
        return None;
    };
    socket.retained.attribute_to(user.id);
    if send_frame(socket, &ServerFrame::Ready { d: Box::new(ready) }).await {
        Some((user, commands_sender, hub_key))
    } else {
        state.gateway_sessions.sessions().remove(&session_id);
        None
    }
}

/// One read per guild, plus a fixed few: the span shows whether that N + 1 starts to matter.
#[tracing::instrument(level = "debug", skip_all, fields(guild_reads = guild_ids.len()))]
async fn build_ready(
    state: &AppState,
    user: &CurrentUser,
    session_id: String,
    guild_ids: &[Snowflake],
) -> Option<Ready> {
    let mut guilds = Vec::with_capacity(guild_ids.len());
    let mut presences = BTreeMap::new();
    for guild_id in guild_ids {
        match state.guilds.get_guild(user.id, *guild_id).await {
            Ok(guild) => {
                guilds.push(guild);
                // From the hub, not the member list: that list stops at its first 1 000 members.
                presences.extend(
                    state
                        .events
                        .visible_presences_of_guild(*guild_id)
                        .into_iter()
                        .map(|presence| (presence.user_id, presence)),
                );
            }
            // Left meanwhile: its GUILD_DELETE is already queued for this session.
            Err(GuildError::NotFound) => {}
            Err(error) => {
                tracing::warn!(%error, "gateway identify: cannot build ready");
                return None;
            }
        }
    }
    let direct_message_channels = match state.messages.list_direct_message_channels(user.id).await {
        Ok(channels) => channels,
        Err(error) => {
            tracing::warn!(%error, "gateway identify: cannot list conversations");
            return None;
        }
    };
    let visible_channel_ids: HashSet<Snowflake> = guilds
        .iter()
        .flat_map(|guild| guild.channels.iter().map(|channel| channel.id))
        .chain(direct_message_channels.iter().map(|channel| channel.id))
        .collect();
    let read_states = match state
        .messages
        .list_my_read_states_in(user.id, &visible_channel_ids)
        .await
    {
        Ok(read_states) => read_states,
        Err(error) => {
            tracing::warn!(%error, "gateway identify: cannot list read states");
            return None;
        }
    };
    let guild_channel_ids: Vec<Snowflake> = guilds
        .iter()
        .flat_map(|guild| guild.channels.iter().map(|channel| channel.id))
        .collect();
    let direct_channel_ids: Vec<Snowflake> = direct_message_channels
        .iter()
        .map(|channel| channel.id)
        .collect();
    let channel_unreads = match state
        .messages
        .list_my_channel_unreads(user.id, &guild_channel_ids, &direct_channel_ids)
        .await
    {
        Ok(channel_unreads) => channel_unreads,
        Err(error) => {
            tracing::warn!(%error, "gateway identify: cannot list unread channels");
            return None;
        }
    };
    let voice_states = visible_voice_states(state, &guilds).await;
    let calls = state.voice.calls_in(user.id, &direct_channel_ids).await;
    let relationships = match state.relationships.list(user.id).await {
        Ok(relationships) => relationships,
        Err(error) => {
            tracing::warn!(%error, "gateway identify: cannot list relationships");
            return None;
        }
    };
    // Friends show their presence without a shared guild (ADR-0025).
    presences.extend(
        relationships
            .iter()
            .filter(|relationship| relationship.kind == RelationshipKind::Friend)
            .filter_map(|relationship| state.events.visible_presence_of(relationship.user.id))
            .map(|presence| (presence.user_id, presence)),
    );
    Some(Ready {
        session_id,
        user: user.clone(),
        guilds,
        read_states,
        online_user_ids: presences.keys().copied().collect(),
        direct_message_channels,
        channel_unreads,
        presences: presences.into_values().collect(),
        relationships,
        may_create_guilds: state
            .guilds
            .may_create_guilds(user.is_instance_administrator),
        voice_states,
        voice_enabled: state.voice.is_available(),
        maximum_attachment_bytes: Some(state.maximum_attachment_bytes),
        calls,
        calls_enabled: state.voice.is_available(),
    })
}

/// Who is connected to the voice channels among `guilds`' channels (those the reader can view).
async fn visible_voice_states(state: &AppState, guilds: &[Guild]) -> Vec<VoiceState> {
    let voice_channel_ids: HashSet<Snowflake> = guilds
        .iter()
        .flat_map(|guild| guild.channels.iter())
        .filter(|channel| channel.kind == ChannelKind::Voice)
        .map(|channel| channel.id)
        .collect();
    state.voice.voice_states_in(&voice_channel_ids).await
}

fn generate_session_id() -> Option<String> {
    let mut bytes = [0u8; SESSION_ID_RANDOM_BYTES];
    getrandom::fill(&mut bytes).ok()?;
    Some(
        bytes
            .iter()
            .flat_map(|byte| [byte >> 4, byte & 0x0F])
            // A nibble is always below 16, so `from_digit` never drops one.
            .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
            .collect(),
    )
}

/// Runs the session until it expires or is cut off, then removes it; the hub announces
/// "offline" if it was the user's last session.
async fn run_session(state: AppState, session_id: String, hub_key: SessionKey, task: SessionTask) {
    let end = task.run().await;
    state.gateway_sessions.sessions().remove(&session_id);
    // Unregistered first: a voice join in flight then sees the session gone (`is_session_live`)
    // instead of inserting a participant after `end_session` looked.
    state.events.unregister_session(hub_key);
    state.voice.end_session(hub_key).await;
    if end == SessionEnd::CutOff {
        tracing::info!(
            "gateway session cut off (too slow, token revoked, or replaced at the per-user cap)"
        );
    }
}

/// What a WebSocket attached to a session acts as.
struct AttachedSession<'a> {
    token: &'a str,
    user: &'a CurrentUser,
    hub_key: SessionKey,
    host_header: Option<String>,
}

/// Voice frames are handled in order, so a leave sent after a join never overtakes it.
async fn handle_voice_frame(state: &AppState, attached: &AttachedSession<'_>, frame: ClientFrame) {
    let user_id = attached.user.id;
    let now = std::time::Instant::now();
    match frame {
        ClientFrame::VoiceJoin {
            channel_id,
            offer_id,
            sdp_offer,
            self_mute,
            self_deaf,
        } => {
            let key = format!("voice-join:{user_id}");
            if !state
                .rate_limiter
                .record_event(&key, VOICE_JOINS_PER_USER, now)
            {
                state.voice.refuse_join(
                    attached.hub_key,
                    channel_id,
                    offer_id,
                    VoiceJoinRefusal::RateLimited,
                );
                return;
            }
            state
                .voice
                .join(VoiceJoinRequest {
                    user_id,
                    session: attached.hub_key,
                    channel_id,
                    offer_id,
                    sdp_offer,
                    self_mute,
                    self_deaf,
                    host_header: attached.host_header.clone(),
                })
                .await;
        }
        ClientFrame::VoiceLeave => state.voice.leave(user_id, attached.hub_key).await,
        ClientFrame::VoiceState {
            self_mute,
            self_deaf,
            self_video,
            self_stream,
        } => {
            let key = format!("voice-state:{user_id}");
            // Over the limit, the change is dropped: the client's next one sets the state anyway.
            if state
                .rate_limiter
                .record_event(&key, VOICE_STATE_CHANGES_PER_USER, now)
            {
                state
                    .voice
                    .set_self_state(
                        user_id,
                        attached.hub_key,
                        SelfVoiceState {
                            self_mute,
                            self_deaf,
                            video: VideoSource::requested(self_video, self_stream),
                        },
                    )
                    .await;
            }
        }
        ClientFrame::VoiceVideoWatch { cameras } => {
            let key = format!("voice-watch:{user_id}");
            // Over the limit, the list is dropped: clients send one per layout change, coalesced.
            if state
                .rate_limiter
                .record_event(&key, VOICE_VIDEO_WATCH_CHANGES_PER_USER, now)
            {
                state
                    .voice
                    .watch_cameras(user_id, attached.hub_key, &cameras)
                    .await;
            }
        }
        ClientFrame::VoicePlaySound { sound_id } => {
            let key = format!("voice-sound:{user_id}");
            // Over the limit, the request is dropped like any refused sound (ADR-0032).
            if state
                .rate_limiter
                .record_event(&key, VOICE_SOUND_REQUESTS_PER_USER, now)
            {
                state
                    .voice
                    .play_sound(user_id, attached.hub_key, sound_id)
                    .await;
            }
        }
        ClientFrame::Identify { .. } | ClientFrame::Resume { .. } | ClientFrame::Heartbeat => {}
    }
}

/// Pumps frames to the socket and answers heartbeats until the client goes away.
async fn run_attached(
    mut socket: GatewaySocket,
    state: &AppState,
    attached: &AttachedSession<'_>,
    mut outgoing_frames: mpsc::Receiver<FrameText>,
) {
    let (token, user) = (attached.token, attached.user);
    let mut heartbeat_deadline = Instant::now() + HEARTBEAT_DEADLINE;
    let mut last_revalidated = Instant::now();
    loop {
        tokio::select! {
            frame = next_client_frame(&mut socket, MAXIMUM_CLIENT_FRAME_BYTES) => match frame {
                Some(ClientFrame::Heartbeat) => {
                    // Heartbeats revalidate the session (logout, disabled account), at most every
                    // 15 s so a client spamming heartbeats cannot load the database.
                    if last_revalidated.elapsed() >= MINIMUM_INTERVAL_BETWEEN_REVALIDATIONS {
                        let still_valid = state
                            .accounts
                            .authenticate(token, now_unix_milliseconds())
                            .await
                            .is_ok_and(|current| current.id == user.id);
                        if !still_valid {
                            return refuse(socket).await;
                        }
                        last_revalidated = Instant::now();
                    }
                    heartbeat_deadline = Instant::now() + HEARTBEAT_DEADLINE;
                    if !send_frame(&mut socket, &ServerFrame::HeartbeatAck).await {
                        return;
                    }
                }
                Some(
                    frame @ (ClientFrame::VoiceJoin { .. }
                    | ClientFrame::VoiceLeave
                    | ClientFrame::VoiceState { .. }
                    | ClientFrame::VoiceVideoWatch { .. }
                    | ClientFrame::VoicePlaySound { .. }),
                ) => handle_voice_frame(state, attached, frame).await,
                // A second identify/resume, malformed JSON or a closed socket ends the connection.
                Some(ClientFrame::Identify { .. } | ClientFrame::Resume { .. }) | None => break,
            },
            frame = outgoing_frames.recv() => match frame {
                Some(text) => {
                    if !send_text(&mut socket, text).await {
                        return;
                    }
                }
                // The session ended (cut off): its invalid-session frame was already sent.
                None => break,
            },
            () = tokio::time::sleep_until(heartbeat_deadline) => break,
        }
    }
    close(socket).await;
}

#[cfg(test)]
pub(crate) mod tests {
    use std::net::SocketAddr;

    use futures_util::{SinkExt as _, StreamExt as _};
    use mellow_protocol::{
        CreateGuildRequest, CreateInviteRequest, GatewayEvent, Presence, PresenceStatus,
        SendMessageRequest,
    };
    use tokio_tungstenite::tungstenite::Message as ClientMessage;

    use super::*;
    use crate::domain::account_rules::RegistrationMode;
    use crate::domain::accounts::tests::{migrated_database, register_request};
    use crate::http::test_support::test_state;

    pub(crate) type ClientSocket = tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >;

    const RECEIVE_TIMEOUT: Duration = Duration::from_secs(5);

    struct Fixture {
        _directory: tempfile::TempDir,
        state: AppState,
        address: SocketAddr,
        owner_token: String,
        member_token: String,
        guild_id: Snowflake,
        general: Snowflake,
    }

    /// Real time: the gateway validates sessions against the clock, so fixtures must too.
    fn now() -> u64 {
        now_unix_milliseconds()
    }

    async fn fixture() -> Fixture {
        fixture_with_sessions(SessionRegistry::default()).await
    }

    async fn fixture_with_sessions(sessions: SessionRegistry) -> Fixture {
        let (directory, database) = migrated_database().await;
        let mut state = test_state(database, RegistrationMode::Open);
        state.gateway_sessions = Arc::new(sessions);
        // Lets a test stand for several clients (`connect_from`) under the per-address limit.
        state.trusted_proxy_networks =
            crate::http::client_address::build_trusted_proxy_networks(true, &[]).into();
        let owner = state
            .accounts
            .register(register_request("owner", "owner@example.org"), now())
            .await
            .unwrap();
        let member = state
            .accounts
            .register(register_request("member", "member@example.org"), now())
            .await
            .unwrap();
        let guild = state
            .guilds
            .create_guild(
                owner.user.id,
                false,
                CreateGuildRequest {
                    name: "Club".into(),
                    initial_categories: None,
                },
                now(),
            )
            .await
            .unwrap();
        let invite = state
            .guilds
            .create_invite(
                owner.user.id,
                guild.id,
                CreateInviteRequest::default(),
                now(),
            )
            .await
            .unwrap();
        state
            .guilds
            .join_with_invite(member.user.id, &invite.code, now())
            .await
            .unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(crate::commands::serve_until_shutdown(
            listener,
            state.clone(),
            std::future::pending(),
        ));
        Fixture {
            _directory: directory,
            state,
            address,
            owner_token: owner.token,
            member_token: member.token,
            guild_id: guild.id,
            general: guild.channels[1].id,
        }
    }

    impl Fixture {
        /// SQLCipher must not be closing connections when the test process exits (ADR-0006).
        async fn close(self) {
            self.state.database.close().await;
        }
    }

    pub(crate) async fn connect(address: SocketAddr) -> ClientSocket {
        let (socket, _) = tokio_tungstenite::connect_async(format!("ws://{address}/gateway?v=1"))
            .await
            .unwrap();
        socket
    }

    /// Connects as `client_address`, forwarded by a reverse proxy on this host.
    async fn connect_from(address: SocketAddr, client_address: &str) -> ClientSocket {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
        let mut request = format!("ws://{address}/gateway?v=1")
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("x-forwarded-for", client_address.parse().unwrap());
        let (socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        socket
    }

    pub(crate) async fn send(socket: &mut ClientSocket, frame: &ClientFrame) {
        socket
            .send(ClientMessage::Text(
                serde_json::to_string(frame).unwrap().into(),
            ))
            .await
            .unwrap();
    }

    pub(crate) async fn receive(socket: &mut ClientSocket) -> ServerFrame {
        loop {
            let message = tokio::time::timeout(RECEIVE_TIMEOUT, socket.next())
                .await
                .expect("no frame within the timeout")
                .expect("socket closed")
                .unwrap();
            if let ClientMessage::Text(text) = message {
                return serde_json::from_str(&text).unwrap();
            }
        }
    }

    /// Skips dispatches until `matches` accepts one; returns its sequence and event.
    pub(crate) async fn receive_dispatch(
        socket: &mut ClientSocket,
        matches: impl Fn(&GatewayEvent) -> bool,
    ) -> (u64, GatewayEvent) {
        loop {
            if let ServerFrame::Dispatch {
                sequence: s,
                event: d,
            } = receive(socket).await
                && matches(&d)
            {
                return (s, *d);
            }
        }
    }

    pub(crate) async fn identified(address: SocketAddr, token: &str) -> (ClientSocket, Ready) {
        let socket = connect(address).await;
        identified_over(socket, token).await
    }

    async fn identified_over(mut socket: ClientSocket, token: &str) -> (ClientSocket, Ready) {
        assert!(matches!(
            receive(&mut socket).await,
            ServerFrame::Hello { .. }
        ));
        send(
            &mut socket,
            &ClientFrame::Identify {
                token: token.into(),
            },
        )
        .await;
        match receive(&mut socket).await {
            ServerFrame::Ready { d } => (socket, *d),
            other => panic!("expected ready, got {other:?}"),
        }
    }

    async fn post_message(
        fixture: &Fixture,
        token: &str,
        content: &str,
    ) -> mellow_protocol::Message {
        let author = fixture
            .state
            .accounts
            .authenticate(token, now())
            .await
            .unwrap();
        fixture
            .state
            .messages
            .send(
                author.id,
                fixture.general,
                SendMessageRequest {
                    content: content.into(),
                    reply_to_id: None,
                    // Unique per message: a repeated nonce returns the first message.
                    nonce: Some(format!("private-{}", content.replace(' ', "-"))),
                    attachment_ids: Vec::new(),
                    forwarded_from: None,
                    poll: None,
                    checklist: None,
                    progress_bar: None,
                    role_menu: None,
                },
                now(),
            )
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn identify_returns_ready_then_live_dispatches_the_nonce_to_its_sender_only() {
        let fixture = fixture().await;
        let (mut socket, ready) = identified(fixture.address, &fixture.member_token).await;
        assert_eq!(ready.user.username, "member");
        assert_eq!(ready.guilds[0].id, fixture.guild_id);
        assert!(ready.online_user_ids.contains(&ready.user.id));
        // The fixture's instance lets everyone create servers.
        assert!(ready.may_create_guilds);
        let (mut sender_socket, _) = identified(fixture.address, &fixture.owner_token).await;

        let posted = post_message(&fixture, &fixture.owner_token, "hello").await;
        let (sequence, event) = receive_dispatch(&mut socket, |event| {
            matches!(event, GatewayEvent::MessageCreate(_))
        })
        .await;
        assert!(sequence >= 1);
        match event {
            GatewayEvent::MessageCreate(message) => {
                assert_eq!(message.id, posted.id);
                assert_eq!(message.nonce, None, "the nonce stays private to the sender");
            }
            other => panic!("unexpected {other:?}"),
        }
        // The sender's own sessions match the event to their pending send by its nonce.
        let (_, event) = receive_dispatch(&mut sender_socket, |event| {
            matches!(event, GatewayEvent::MessageCreate(_))
        })
        .await;
        match event {
            GatewayEvent::MessageCreate(message) => {
                assert_eq!(message.id, posted.id);
                assert_eq!(message.nonce.as_deref(), Some("private-hello"));
            }
            other => panic!("unexpected {other:?}"),
        }
        fixture.close().await;
    }

    #[tokio::test]
    async fn ready_tells_where_each_channel_stands_with_unread_mentions() {
        let fixture = fixture().await;
        post_message(&fixture, &fixture.owner_token, "hi @member").await;
        let posted = post_message(&fixture, &fixture.owner_token, "and @member again").await;
        let (_socket, ready) = identified(fixture.address, &fixture.member_token).await;
        fixture.close().await;

        assert_eq!(
            ready.channel_unreads,
            [mellow_protocol::ChannelUnread {
                channel_id: posted.channel_id,
                last_message_id: posted.id,
                mention_count: 2,
            }]
        );
    }

    #[tokio::test]
    #[cfg_attr(
        windows,
        ignore = "Windows resets the socket instead of delivering the close frame; the server refuses Windows for now"
    )]
    async fn heartbeats_are_acknowledged_until_the_session_is_revoked() {
        let fixture = fixture().await;
        let (mut socket, _) = identified(fixture.address, &fixture.member_token).await;
        send(&mut socket, &ClientFrame::Heartbeat).await;
        loop {
            match receive(&mut socket).await {
                ServerFrame::HeartbeatAck => break,
                ServerFrame::Dispatch { .. } => {}
                other => panic!("unexpected {other:?}"),
            }
        }
        fixture
            .state
            .accounts
            .logout(&fixture.member_token)
            .await
            .unwrap();
        send(&mut socket, &ClientFrame::Heartbeat).await;
        loop {
            match receive(&mut socket).await {
                ServerFrame::InvalidSession => break,
                ServerFrame::Dispatch { .. } => {}
                other => panic!("unexpected {other:?}"),
            }
        }
        fixture.close().await;
    }

    #[tokio::test]
    async fn a_bad_token_or_version_is_refused() {
        let fixture = fixture().await;
        let mut socket = connect(fixture.address).await;
        receive(&mut socket).await;
        send(
            &mut socket,
            &ClientFrame::Identify {
                token: "mlw_nope".into(),
            },
        )
        .await;
        assert_eq!(receive(&mut socket).await, ServerFrame::InvalidSession);

        let wrong_version =
            tokio_tungstenite::connect_async(format!("ws://{}/gateway?v=2", fixture.address)).await;
        assert!(
            wrong_version.is_err(),
            "the upgrade is refused with a JSON 400"
        );
        fixture.close().await;
    }

    #[tokio::test]
    async fn a_dropped_client_resumes_and_receives_what_it_missed() {
        let fixture = fixture().await;
        let (mut socket, ready) = identified(fixture.address, &fixture.member_token).await;
        let first = post_message(&fixture, &fixture.owner_token, "before the drop").await;
        let (last_sequence, _) = receive_dispatch(
            &mut socket,
            |event| matches!(event, GatewayEvent::MessageCreate(message) if message.id == first.id),
        )
        .await;
        drop(socket);
        let missed = post_message(&fixture, &fixture.owner_token, "while away").await;

        let mut resumed = connect(fixture.address).await;
        receive(&mut resumed).await;
        send(
            &mut resumed,
            &ClientFrame::Resume {
                token: fixture.member_token.clone(),
                session_id: ready.session_id.clone(),
                last_sequence,
            },
        )
        .await;
        let (_, event) = receive_dispatch(&mut resumed, |_| true).await;
        assert!(matches!(event, GatewayEvent::MessageCreate(message) if message.id == missed.id));
        assert_eq!(receive(&mut resumed).await, ServerFrame::Resumed);

        // Another user cannot take over the session.
        let mut hijack = connect(fixture.address).await;
        receive(&mut hijack).await;
        send(
            &mut hijack,
            &ClientFrame::Resume {
                token: fixture.owner_token.clone(),
                session_id: ready.session_id,
                last_sequence: 0,
            },
        )
        .await;
        assert_eq!(receive(&mut hijack).await, ServerFrame::InvalidSession);
        fixture.close().await;
    }

    #[tokio::test]
    async fn members_see_each_other_come_online() {
        let fixture = fixture().await;
        let (mut owner_socket, _) = identified(fixture.address, &fixture.owner_token).await;
        let (_member_socket, member_ready) =
            identified(fixture.address, &fixture.member_token).await;
        let (_, event) = receive_dispatch(&mut owner_socket, |event| {
            matches!(event, GatewayEvent::PresenceUpdate(presence) if presence.user_id == member_ready.user.id)
        })
        .await;
        assert!(matches!(
            event,
            GatewayEvent::PresenceUpdate(Presence {
                status: PresenceStatus::Online,
                ..
            })
        ));
        fixture.close().await;
    }

    #[tokio::test]
    async fn an_invisible_member_connecting_is_announced_to_no_one() {
        let fixture = fixture().await;
        let member = fixture
            .state
            .accounts
            .update_presence(
                &fixture.member_token,
                mellow_protocol::UpdatePresenceRequest {
                    status: mellow_protocol::ChosenStatus::Invisible,
                    custom_status: Some("Hidden".into()),
                },
                now(),
            )
            .await
            .unwrap();
        let (mut owner_socket, _) = identified(fixture.address, &fixture.owner_token).await;
        let (_member_socket, member_ready) =
            identified(fixture.address, &fixture.member_token).await;
        assert_eq!(
            member_ready.user.status,
            mellow_protocol::ChosenStatus::Invisible
        );
        // Anything published now reaches the owner after the member's identify.
        let marker = GatewayEvent::TypingStart {
            guild_id: Some(fixture.guild_id),
            channel_id: fixture.general,
            user_id: member.id,
        };
        fixture
            .state
            .events
            .publish_to_guild(fixture.guild_id, &marker);
        let (_, before_marker) = receive_dispatch(&mut owner_socket, |event| {
            *event == marker
                || matches!(event, GatewayEvent::PresenceUpdate(presence) if presence.user_id == member.id)
        })
        .await;
        assert_eq!(before_marker, marker, "the member was announced");
        let (_, owner_ready) = identified(fixture.address, &fixture.owner_token).await;
        assert!(!owner_ready.online_user_ids.contains(&member.id));
        assert!(
            owner_ready
                .presences
                .iter()
                .all(|presence| presence.user_id != member.id)
        );
        fixture.close().await;
    }

    #[tokio::test]
    async fn joining_and_leaving_a_guild_updates_live_sessions() {
        let fixture = fixture().await;
        let newcomer = fixture
            .state
            .accounts
            .register(register_request("newcomer", "newcomer@example.org"), now())
            .await
            .unwrap();
        let (mut newcomer_socket, ready) = identified(fixture.address, &newcomer.token).await;
        assert_eq!(ready.guilds, Vec::new());
        let (mut owner_socket, _) = identified(fixture.address, &fixture.owner_token).await;

        let owner = fixture
            .state
            .accounts
            .authenticate(&fixture.owner_token, now())
            .await
            .unwrap();
        let invite = fixture
            .state
            .guilds
            .create_invite(
                owner.id,
                fixture.guild_id,
                CreateInviteRequest::default(),
                now(),
            )
            .await
            .unwrap();
        fixture
            .state
            .guilds
            .join_with_invite(newcomer.user.id, &invite.code, now())
            .await
            .unwrap();
        receive_dispatch(&mut newcomer_socket, |event| {
            matches!(event, GatewayEvent::GuildCreate(guild) if guild.id == fixture.guild_id)
        })
        .await;
        receive_dispatch(&mut owner_socket, |event| {
            matches!(event, GatewayEvent::GuildMemberAdd { member, .. } if member.user.id == newcomer.user.id)
        })
        .await;

        // The newcomer now receives the guild's messages.
        let posted = post_message(&fixture, &fixture.owner_token, "welcome").await;
        receive_dispatch(&mut newcomer_socket, |event| {
            matches!(event, GatewayEvent::MessageCreate(message) if message.id == posted.id)
        })
        .await;

        fixture
            .state
            .guilds
            .leave_guild(newcomer.user.id, fixture.guild_id)
            .await
            .unwrap();
        receive_dispatch(
            &mut newcomer_socket,
            |event| matches!(event, GatewayEvent::GuildDelete { id } if *id == fixture.guild_id),
        )
        .await;
        receive_dispatch(&mut owner_socket, |event| {
            matches!(event, GatewayEvent::GuildMemberRemove { user_id, .. } if *user_id == newcomer.user.id)
        })
        .await;
        fixture.close().await;
    }

    #[tokio::test]
    async fn role_changes_reach_live_sessions() {
        let fixture = fixture().await;
        let (mut owner_socket, _) = identified(fixture.address, &fixture.owner_token).await;
        let owner = fixture
            .state
            .accounts
            .authenticate(&fixture.owner_token, now())
            .await
            .unwrap();
        let guilds = &fixture.state.guilds;
        let role = guilds
            .create_role(
                owner.id,
                fixture.guild_id,
                mellow_protocol::CreateRoleRequest {
                    name: "Moderator".into(),
                    color: 0,
                    permissions: mellow_protocol::Permissions::KICK_MEMBERS,
                    is_displayed_separately: false,
                    is_mentionable: false,
                },
                now(),
            )
            .await
            .unwrap();
        receive_dispatch(&mut owner_socket, |event| {
            matches!(event, GatewayEvent::GuildRolesUpdate { roles, .. }
                if roles.iter().any(|listed| listed.id == role.id))
        })
        .await;
        guilds
            .add_member_role(owner.id, fixture.guild_id, owner.id, role.id)
            .await
            .unwrap();
        receive_dispatch(&mut owner_socket, |event| {
            matches!(event, GatewayEvent::GuildMemberUpdate { user_id, role_ids, .. }
                if *user_id == owner.id && *role_ids == [role.id])
        })
        .await;
        let second = guilds
            .create_role(
                owner.id,
                fixture.guild_id,
                mellow_protocol::CreateRoleRequest {
                    name: "Helper".into(),
                    color: 0,
                    permissions: mellow_protocol::Permissions::empty(),
                    is_displayed_separately: false,
                    is_mentionable: false,
                },
                now(),
            )
            .await
            .unwrap();
        // Helper was created last, so it sits below Moderator: put it on top.
        guilds
            .reorder_roles(
                owner.id,
                fixture.guild_id,
                mellow_protocol::ReorderRolesRequest {
                    role_ids: vec![role.id, second.id],
                },
            )
            .await
            .unwrap();
        receive_dispatch(&mut owner_socket, |event| {
            matches!(event, GatewayEvent::GuildRolesUpdate { roles, .. }
                if roles.last().is_some_and(|top| top.id == second.id))
        })
        .await;
        guilds
            .delete_role(owner.id, fixture.guild_id, role.id)
            .await
            .unwrap();
        receive_dispatch(&mut owner_socket, |event| {
            matches!(event, GatewayEvent::GuildRolesUpdate { roles, .. }
                if roles.iter().all(|listed| listed.id != role.id))
        })
        .await;
        fixture.close().await;
    }

    #[tokio::test]
    async fn a_banned_member_loses_the_guild_on_live_sessions() {
        let fixture = fixture().await;
        let banned = fixture
            .state
            .accounts
            .register(register_request("banned", "banned@example.org"), now())
            .await
            .unwrap();
        let owner = fixture
            .state
            .accounts
            .authenticate(&fixture.owner_token, now())
            .await
            .unwrap();
        let invite = fixture
            .state
            .guilds
            .create_invite(
                owner.id,
                fixture.guild_id,
                CreateInviteRequest::default(),
                now(),
            )
            .await
            .unwrap();
        fixture
            .state
            .guilds
            .join_with_invite(banned.user.id, &invite.code, now())
            .await
            .unwrap();
        let (mut banned_socket, _) = identified(fixture.address, &banned.token).await;
        let (mut owner_socket, _) = identified(fixture.address, &fixture.owner_token).await;
        fixture
            .state
            .guilds
            .ban_member(
                owner.id,
                fixture.guild_id,
                banned.user.id,
                mellow_protocol::CreateBanRequest::default(),
                now(),
            )
            .await
            .unwrap();
        receive_dispatch(
            &mut banned_socket,
            |event| matches!(event, GatewayEvent::GuildDelete { id } if *id == fixture.guild_id),
        )
        .await;
        receive_dispatch(&mut owner_socket, |event| {
            matches!(event, GatewayEvent::GuildMemberRemove { user_id, .. } if *user_id == banned.user.id)
        })
        .await;
        fixture.close().await;
    }

    #[tokio::test]
    async fn reloads_never_lock_a_user_out_but_open_sockets_keep_the_session_cap() {
        let fixture = fixture().await;
        let member_id = fixture
            .state
            .accounts
            .authenticate(&fixture.member_token, now())
            .await
            .unwrap()
            .id;
        for cycle in 1..=MAXIMUM_SESSIONS_PER_USER + 2 {
            let socket = connect_from(fixture.address, &format!("203.0.113.{cycle}")).await;
            let (mut socket, _ready) = identified_over(socket, &fixture.member_token).await;
            socket.close(None).await.unwrap();
            while socket.next().await.is_some() {}
            // The session task learns of the detach asynchronously; wait for it like a reload
            // that comes a moment later would.
            let expected_waiting = cycle.min(MAXIMUM_SESSIONS_PER_USER);
            tokio::time::timeout(RECEIVE_TIMEOUT, async {
                while fixture
                    .state
                    .events
                    .count_live_sessions_waiting_for_resume(member_id)
                    != expected_waiting
                {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .expect("the closed session waits for a resume");
        }

        let mut open_sockets = Vec::new();
        for _ in 0..MAXIMUM_SESSIONS_PER_USER {
            let socket = connect_from(fixture.address, "203.0.113.100").await;
            open_sockets.push(identified_over(socket, &fixture.member_token).await.0);
        }
        let mut one_too_many = connect_from(fixture.address, "203.0.113.101").await;
        assert!(matches!(
            receive(&mut one_too_many).await,
            ServerFrame::Hello { .. }
        ));
        send(
            &mut one_too_many,
            &ClientFrame::Identify {
                token: fixture.member_token.clone(),
            },
        )
        .await;
        assert!(matches!(
            receive(&mut one_too_many).await,
            ServerFrame::InvalidSession
        ));
        drop(open_sockets);
        fixture.close().await;
    }

    #[tokio::test]
    async fn logout_ends_the_live_session_immediately() {
        let fixture = fixture().await;
        let (mut socket, _) = identified(fixture.address, &fixture.member_token).await;
        fixture
            .state
            .accounts
            .logout(&fixture.member_token)
            .await
            .unwrap();
        loop {
            match receive(&mut socket).await {
                ServerFrame::InvalidSession => break,
                ServerFrame::Dispatch { .. } => {}
                other => panic!("unexpected {other:?}"),
            }
        }
        fixture.close().await;
    }

    #[tokio::test]
    async fn the_web_client_identifies_with_its_cookie_and_other_sites_are_refused() {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;

        let fixture = fixture().await;
        let request_from = |origin: &str| {
            let mut request = format!("ws://{}/gateway?v=1", fixture.address)
                .into_client_request()
                .unwrap();
            let headers = request.headers_mut();
            headers.insert(
                "cookie",
                format!("__Host-mellow_session={}", fixture.member_token)
                    .parse()
                    .unwrap(),
            );
            headers.insert("origin", origin.parse().unwrap());
            request
        };
        let cross_site =
            tokio_tungstenite::connect_async(request_from("https://evil.example")).await;
        let (mut socket, _) =
            tokio_tungstenite::connect_async(request_from(&format!("http://{}", fixture.address)))
                .await
                .unwrap();
        assert!(matches!(
            receive(&mut socket).await,
            ServerFrame::Hello { .. }
        ));
        send(
            &mut socket,
            &ClientFrame::Identify {
                token: String::new(),
            },
        )
        .await;
        let ready = receive(&mut socket).await;
        fixture.close().await;

        assert!(cross_site.is_err(), "the upgrade is refused");
        assert!(matches!(ready, ServerFrame::Ready { .. }));
    }

    /// Six servers of 50 channels with the longest topics: about 360 KB of the owner's `READY`.
    async fn give_the_owner_a_large_ready(fixture: &Fixture) {
        let owner = fixture
            .state
            .accounts
            .authenticate(&fixture.owner_token, now())
            .await
            .unwrap();
        let channels = (0..crate::domain::guild_rules::MAXIMUM_INITIAL_TEXT_CHANNELS)
            .map(|index| mellow_protocol::InitialTextChannel {
                name: format!("channel-{index}"),
                topic: "t".repeat(crate::domain::guild_rules::MAXIMUM_CHANNEL_TOPIC_LENGTH),
            })
            .collect::<Vec<_>>();
        for index in 0..6 {
            fixture
                .state
                .guilds
                .create_guild(
                    owner.id,
                    false,
                    CreateGuildRequest {
                        name: format!("Large {index}"),
                        initial_categories: Some(vec![mellow_protocol::InitialCategory {
                            name: "Text".into(),
                            channels: channels.clone(),
                        }]),
                    },
                    now(),
                )
                .await
                .unwrap();
        }
    }

    #[tokio::test]
    async fn a_ready_larger_than_the_former_256_kib_write_buffer_still_arrives() {
        const FORMER_WRITE_BUFFER_BYTES: usize = 256 * 1024;
        let fixture = fixture().await;
        give_the_owner_a_large_ready(&fixture).await;

        let (_socket, ready) = identified(fixture.address, &fixture.owner_token).await;
        fixture.close().await;

        assert_eq!(ready.guilds.len(), 7);
        let ready_bytes = serde_json::to_string(&ServerFrame::Ready { d: Box::new(ready) })
            .unwrap()
            .len();
        assert!(
            ready_bytes > FORMER_WRITE_BUFFER_BYTES,
            "the fixture must exceed the former limit, got {ready_bytes} bytes"
        );
    }

    /// Skips text frames when `skipping_text`, then expects a close with 1013 (try again later).
    async fn expect_busy_close(socket: &mut ClientSocket, skipping_text: bool) {
        let close_code = loop {
            match tokio::time::timeout(RECEIVE_TIMEOUT, socket.next())
                .await
                .expect("no frame within the timeout")
            {
                Some(Ok(ClientMessage::Close(frame))) => break frame.map(|frame| frame.code),
                Some(Ok(ClientMessage::Text(text))) if !skipping_text => {
                    panic!("expected a close, got {text}")
                }
                Some(Ok(_)) => {}
                other => panic!("expected a close, got {other:?}"),
            }
        };
        assert_eq!(
            close_code,
            Some(tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::Again)
        );
    }

    async fn assert_closed_as_busy(socket: &mut ClientSocket) {
        expect_busy_close(socket, false).await;
    }

    fn registry_with_budgets(total_bytes: usize, bytes_per_user: usize) -> Arc<SessionRegistry> {
        Arc::new(SessionRegistry::with_retained_large_frame_budgets(
            total_bytes,
            bytes_per_user,
        ))
    }

    #[test]
    fn retained_bytes_follow_the_output_buffer_growth_and_come_back_on_close() {
        const TOTAL_BYTES: usize = 1024 * 1024;
        let registry = registry_with_budgets(TOTAL_BYTES, TOTAL_BYTES);
        let user_id = Snowflake::from_raw(7);
        let mut retained = RetainedFrameBytes::new(registry.clone());
        retained.attribute_to(user_id);
        let held_by = |registry: &SessionRegistry| {
            let held = TOTAL_BYTES - registry.retained_large_frame_bytes.available_permits();
            let by_user = registry
                .retained_large_frame_bytes_by_user()
                .get(&user_id)
                .copied();
            (held, by_user)
        };

        assert!(retained.cover_frame(1_000));
        assert_eq!(held_by(&registry), (0, None));
        // A `READY` of 300 000 bytes: the buffer grows to the frame and its header.
        let ready_capacity = 300_000 + MAXIMUM_FRAME_HEADER_BYTES;
        assert!(retained.cover_frame(300_000));
        let held = ready_capacity - FRAME_BYTES_WITHOUT_BUDGET;
        assert_eq!(held_by(&registry), (held, Some(held)));
        // A larger dispatch doubles the capacity, more than the frame alone needs.
        assert!(retained.cover_frame(400_000));
        let held = 2 * ready_capacity - FRAME_BYTES_WITHOUT_BUDGET;
        assert_eq!(held_by(&registry), (held, Some(held)));
        // Anything within that capacity takes nothing more.
        assert!(retained.cover_frame(500_000));
        assert_eq!(held_by(&registry), (held, Some(held)));

        drop(retained);
        assert_eq!(held_by(&registry), (0, None));
    }

    #[test]
    fn one_user_cannot_hold_more_than_their_share_of_the_budget() {
        // A 400 000-byte frame holds 137 870 bytes: one per user fits, two do not.
        let registry = registry_with_budgets(10 * 1024 * 1024, 200 * 1024);
        let (heavy, other) = (Snowflake::from_raw(1), Snowflake::from_raw(2));
        let socket_of = |user_id| {
            let mut retained = RetainedFrameBytes::new(registry.clone());
            retained.attribute_to(user_id);
            retained
        };
        let mut first = socket_of(heavy);
        let mut second = socket_of(heavy);
        let mut someone_else = socket_of(other);

        assert!(first.cover_frame(400_000));
        assert!(!second.cover_frame(400_000));
        assert!(someone_else.cover_frame(400_000));
        drop(first);
        assert!(second.cover_frame(400_000));
    }

    #[test]
    fn an_unauthenticated_socket_never_takes_from_the_budget() {
        let registry = registry_with_budgets(1024 * 1024, 1024 * 1024);
        let mut retained = RetainedFrameBytes::new(registry.clone());
        assert!(retained.cover_frame(FRAME_BYTES_WITHOUT_BUDGET - MAXIMUM_FRAME_HEADER_BYTES));
        assert!(!retained.cover_frame(FRAME_BYTES_WITHOUT_BUDGET));
        assert_eq!(
            registry.retained_large_frame_bytes.available_permits(),
            1024 * 1024
        );
    }

    #[tokio::test]
    async fn a_dispatch_the_budget_cannot_cover_closes_a_live_session_as_busy() {
        // Small frames need nothing: the member's `READY` goes through, a large `GUILD_CREATE`
        // does not.
        let fixture = fixture_with_sessions(SessionRegistry::with_retained_large_frame_budgets(
            1024,
            MAXIMUM_RETAINED_LARGE_FRAME_BYTES_PER_USER,
        ))
        .await;
        let owner = fixture
            .state
            .accounts
            .authenticate(&fixture.owner_token, now())
            .await
            .unwrap();
        let member = fixture
            .state
            .accounts
            .authenticate(&fixture.member_token, now())
            .await
            .unwrap();
        let (mut socket, _) = identified(fixture.address, &fixture.member_token).await;
        // 270 channels with the longest topics: a `GUILD_CREATE` of about 320 KB.
        let topic = "t".repeat(crate::domain::guild_rules::MAXIMUM_CHANNEL_TOPIC_LENGTH);
        let large = fixture
            .state
            .guilds
            .create_guild(
                owner.id,
                false,
                CreateGuildRequest {
                    name: "Large".into(),
                    initial_categories: None,
                },
                now(),
            )
            .await
            .unwrap();
        for index in 0..270 {
            fixture
                .state
                .guilds
                .create_channel(
                    owner.id,
                    large.id,
                    mellow_protocol::CreateChannelRequest {
                        kind: ChannelKind::Text,
                        name: format!("channel-{index}"),
                        topic: topic.clone(),
                        parent_id: None,
                        user_limit: None,
                    },
                    now(),
                )
                .await
                .unwrap();
        }
        let invite = fixture
            .state
            .guilds
            .create_invite(owner.id, large.id, CreateInviteRequest::default(), now())
            .await
            .unwrap();
        fixture
            .state
            .guilds
            .join_with_invite(member.id, &invite.code, now())
            .await
            .unwrap();

        expect_busy_close(&mut socket, true).await;
        fixture.close().await;
    }

    #[tokio::test]
    async fn large_frames_share_a_memory_budget_that_closing_sockets_give_back() {
        // A `READY` of about 360 KB keeps about 100 KB beyond the uncounted 256 KiB: room for
        // one such socket, not two.
        const BUDGET_BYTES: usize = 150 * 1024;
        let fixture = fixture_with_sessions(SessionRegistry::with_retained_large_frame_budgets(
            BUDGET_BYTES,
            MAXIMUM_RETAINED_LARGE_FRAME_BYTES_PER_USER,
        ))
        .await;
        give_the_owner_a_large_ready(&fixture).await;
        let budget = fixture
            .state
            .gateway_sessions
            .retained_large_frame_bytes
            .clone();

        let (first, _) = identified(fixture.address, &fixture.owner_token).await;
        assert!(budget.available_permits() < BUDGET_BYTES / 2);

        let mut second = connect(fixture.address).await;
        assert!(matches!(
            receive(&mut second).await,
            ServerFrame::Hello { .. }
        ));
        send(
            &mut second,
            &ClientFrame::Identify {
                token: fixture.owner_token.clone(),
            },
        )
        .await;
        assert_closed_as_busy(&mut second).await;

        // The first socket closing gives its share back.
        drop(first);
        let mut checks = 0;
        while budget.available_permits() < BUDGET_BYTES {
            checks += 1;
            assert!(
                checks < 500,
                "the closed socket kept its share of the budget"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let (_third, ready) = identified(fixture.address, &fixture.owner_token).await;
        fixture.close().await;
        assert_eq!(ready.guilds.len(), 7);
    }

    #[tokio::test]
    async fn an_oversized_client_frame_closes_the_connection() {
        let fixture = fixture().await;
        let mut socket = connect(fixture.address).await;
        receive(&mut socket).await;
        let oversized = format!(
            r#"{{"op":"identify","d":{{"token":"{}"}}}}"#,
            "x".repeat(MAXIMUM_CLIENT_FRAME_BYTES)
        );
        let _ = socket.send(ClientMessage::Text(oversized.into())).await;
        assert_eq!(receive(&mut socket).await, ServerFrame::InvalidSession);
        let next = tokio::time::timeout(RECEIVE_TIMEOUT, socket.next())
            .await
            .unwrap();
        assert!(
            matches!(next, None | Some(Err(_) | Ok(ClientMessage::Close(_)))),
            "{next:?}"
        );
        fixture.close().await;
    }

    #[tokio::test]
    async fn frames_before_identify_stay_small_even_though_voice_offers_may_be_larger() {
        let fixture = fixture().await;
        let mut socket = connect(fixture.address).await;
        receive(&mut socket).await;
        // A valid identify, padded with JSON whitespace: fits the socket's limit (a voice offer),
        // not the 4 KiB allowed before identify.
        let padded_identify = format!(
            r#"{{"op":"identify","d":{{"token":"{}"}}}}{}"#,
            fixture.owner_token,
            " ".repeat(MAXIMUM_FRAME_BYTES_BEFORE_IDENTIFY)
        );
        socket
            .send(ClientMessage::Text(padded_identify.into()))
            .await
            .unwrap();
        assert_eq!(receive(&mut socket).await, ServerFrame::InvalidSession);
        fixture.close().await;
    }
}
