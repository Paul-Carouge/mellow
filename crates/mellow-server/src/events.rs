//! In-process event fan-out to gateway sessions (ARCHITECTURE.md §4.8). The domain publishes
//! here after each committed change; the gateway turns events into frames.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use mellow_protocol::{ChosenStatus, GatewayEvent, Presence, PresenceStatus, Snowflake};
use tokio::sync::{Notify, mpsc};

use crate::domain::session_token::SessionTokenSha256;

/// Events queued per session before it counts as too slow and is dropped (it then resumes or
/// resynchronises through REST, instead of slowing everyone else down).
const SESSION_EVENT_QUEUE_CAPACITY: usize = 512;

/// An event serialized once at publish time and shared by every receiving session, so memory and
/// CPU do not grow with the number of sessions.
#[derive(Debug)]
pub(crate) struct PublishedEvent {
    /// The JSON of the `GatewayEvent`, ready to be placed as the `d` of a dispatch frame.
    pub(crate) payload_json: Arc<str>,
}

pub(crate) type SharedEvent = Arc<PublishedEvent>;

fn published(event: &GatewayEvent) -> Option<SharedEvent> {
    match serde_json::to_string(event) {
        Ok(json) => Some(Arc::new(PublishedEvent {
            payload_json: json.into(),
        })),
        Err(error) => {
            tracing::error!(%error, "cannot serialize a gateway event");
            None
        }
    }
}

/// Who an event goes to: a guild's sessions, those of some of its members (a restricted
/// channel, ADR-0015), or every session of some users (a conversation's participants).
#[derive(Debug)]
pub(crate) enum Recipients<'a> {
    Guild(Snowflake),
    GuildMembers(Snowflake, &'a HashSet<Snowflake>),
    Users(&'a [Snowflake]),
}

/// Identifies one gateway session inside the hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SessionKey(u64);

#[derive(Debug)]
struct SessionEntry {
    user_id: Snowflake,
    token_sha256: SessionTokenSha256,
    guild_ids: HashSet<Snowflake>,
    /// `None` once the session was cut off (too slow, its token revoked, or replaced at the
    /// per-user cap while waiting for a resume); the entry stays until
    /// `unregister_session` so presence is computed from live sessions only once.
    sender: Option<mpsc::Sender<SharedEvent>>,
    /// Set by the session task while no socket is attached after one was: such a session is the
    /// first to go when its user reaches the session cap.
    is_waiting_for_resume: bool,
}

#[derive(Debug, Default)]
struct HubState {
    next_session_key: u64,
    sessions: HashMap<SessionKey, SessionEntry>,
    guild_sessions: HashMap<Snowflake, HashSet<SessionKey>>,
    user_sessions: HashMap<Snowflake, HashSet<SessionKey>>,
    /// The chosen status and custom status of each user with a session; `None` until read from
    /// the database, and then shown to no one.
    chosen_presences: HashMap<Snowflake, Option<ChosenPresence>>,
    /// The friends of each user with a session, who see their presence without a shared guild
    /// (ADR-0025).
    friend_ids: HashMap<Snowflake, HashSet<Snowflake>>,
}

/// No `Default`: a presence not read yet must stay hidden, never be taken for "online".
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChosenPresence {
    pub(crate) status: ChosenStatus,
    pub(crate) custom_status: Option<String>,
    /// `users.presence_version`: a read or write older than the one applied is dropped, so a
    /// slow identify cannot undo a newer pick.
    pub(crate) version: u64,
}

/// What others see of `chosen`: nothing while invisible.
fn visible_presence(user_id: Snowflake, chosen: &ChosenPresence) -> Option<Presence> {
    let status = match chosen.status {
        ChosenStatus::Online => PresenceStatus::Online,
        ChosenStatus::Idle => PresenceStatus::Idle,
        ChosenStatus::DoNotDisturb => PresenceStatus::DoNotDisturb,
        ChosenStatus::Invisible => return None,
    };
    Some(Presence {
        user_id,
        status,
        custom_status: chosen.custom_status.clone(),
    })
}

fn offline(user_id: Snowflake) -> Presence {
    Presence {
        user_id,
        status: PresenceStatus::Offline,
        custom_status: None,
    }
}

impl HubState {
    /// Dropping the sender ends the session task, which tells its client to resynchronise.
    fn cut_off(&mut self, key: SessionKey) {
        if let Some(entry) = self.sessions.get_mut(&key) {
            entry.sender = None;
            // `guild_ids` is kept: the "offline" announcement at unregistration still needs it.
            for guild_id in &entry.guild_ids {
                if let Some(keys) = self.guild_sessions.get_mut(guild_id) {
                    keys.remove(&key);
                    if keys.is_empty() {
                        self.guild_sessions.remove(guild_id);
                    }
                }
            }
        }
    }

    /// Queues `event` for `keys`; sessions whose queue is full or closed are cut off.
    fn send_to(&mut self, keys: impl IntoIterator<Item = SessionKey>, event: &SharedEvent) {
        let slow_sessions: Vec<SessionKey> = keys
            .into_iter()
            .filter(|key| {
                self.sessions.get(key).is_some_and(|entry| {
                    entry
                        .sender
                        .as_ref()
                        .is_some_and(|sender| sender.try_send(event.clone()).is_err())
                })
            })
            .collect();
        for key in slow_sessions {
            self.cut_off(key);
        }
    }

    fn keys_of_guild(&self, guild_id: Snowflake) -> Vec<SessionKey> {
        self.guild_sessions
            .get(&guild_id)
            .map(|keys| keys.iter().copied().collect())
            .unwrap_or_default()
    }

    fn keys_of_user(&self, user_id: Snowflake) -> Vec<SessionKey> {
        self.user_sessions
            .get(&user_id)
            .map(|keys| keys.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Each session once, even when a user is named twice.
    fn keys_of_recipients(&self, recipients: &Recipients<'_>) -> Vec<SessionKey> {
        match recipients {
            Recipients::Guild(guild_id) => self.keys_of_guild(*guild_id),
            Recipients::GuildMembers(guild_id, user_ids) => self
                .keys_of_guild(*guild_id)
                .into_iter()
                .filter(|key| {
                    self.sessions
                        .get(key)
                        .is_some_and(|entry| user_ids.contains(&entry.user_id))
                })
                .collect(),
            Recipients::Users(user_ids) => user_ids
                .iter()
                .flat_map(|user_id| self.keys_of_user(*user_id))
                .collect::<HashSet<SessionKey>>()
                .into_iter()
                .collect(),
        }
    }

    /// Whether live sessions of `a` and `b` are subscribed to a common guild.
    fn share_a_live_guild(&self, a: Snowflake, b: Snowflake) -> bool {
        let guilds_of = |user_id: Snowflake| -> HashSet<Snowflake> {
            self.keys_of_user(user_id)
                .iter()
                .filter_map(|key| self.sessions.get(key))
                .flat_map(|entry| entry.guild_ids.iter().copied())
                .collect()
        };
        !guilds_of(a).is_disjoint(&guilds_of(b))
    }

    fn visible_presence_of(&self, user_id: Snowflake) -> Option<Presence> {
        self.chosen_presences
            .get(&user_id)
            .and_then(Option::as_ref)
            .and_then(|chosen| visible_presence(user_id, chosen))
    }

    /// Sends `user_id`'s presence once to every session of `guild_ids` and of their friends.
    fn publish_presence(
        &mut self,
        user_id: Snowflake,
        guild_ids: impl IntoIterator<Item = Snowflake>,
        presence: Presence,
    ) {
        let Some(event) = published(&GatewayEvent::PresenceUpdate(presence)) else {
            return;
        };
        let mut keys: HashSet<SessionKey> = guild_ids
            .into_iter()
            .flat_map(|guild_id| self.keys_of_guild(guild_id))
            .collect();
        let friends: Vec<Snowflake> = self
            .friend_ids
            .get(&user_id)
            .map(|ids| ids.iter().copied().collect())
            .unwrap_or_default();
        for friend_id in friends {
            keys.extend(self.keys_of_user(friend_id));
        }
        self.send_to(keys, &event);
    }
}

/// The access changes noted since the voice service last looked.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct AccessChanges {
    pub(crate) guild_ids: HashSet<Snowflake>,
    /// Groups someone joined or left (ADR-0062).
    pub(crate) conversation_ids: HashSet<Snowflake>,
    /// Two people whose relationship changed: a block, a friendship or request ended.
    pub(crate) relationship_pairs: HashSet<(Snowflake, Snowflake)>,
}

impl AccessChanges {
    fn is_empty(&self) -> bool {
        self.guild_ids.is_empty()
            && self.conversation_ids.is_empty()
            && self.relationship_pairs.is_empty()
    }
}

/// Registering more sessions than allowed for one user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TooManySessions;

#[derive(Debug, Default)]
pub(crate) struct EventHub {
    state: Mutex<HubState>,
    /// Guilds where who may view, connect or speak may have changed since the voice service last
    /// looked (ADR-0030); a set, so a burst of changes costs one re-evaluation per guild.
    guilds_with_access_changes: Mutex<HashSet<Snowflake>>,
    /// Groups and relationships that changed since the voice service last re-checked the calls
    /// (ADR-0062); `guild_ids` stays empty here.
    conversation_access_changes: Mutex<AccessChanges>,
    guild_access_changed: Notify,
}

impl EventHub {
    fn state(&self) -> std::sync::MutexGuard<'_, HubState> {
        // The maps stay consistent even if a holder panicked mid-update: every update is a
        // single insert or remove.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Registers a session (subscribed to no guild yet), if the user has fewer than
    /// `maximum_sessions_per_user` live sessions; the check and the insert are atomic. At the cap,
    /// the user's oldest session waiting for a resume is cut off to make room: a reload leaves one
    /// behind for `RESUME_WINDOW`, and reloads must not lock the user out. Sessions with a socket
    /// attached (or still identifying) keep the hard cap.
    pub(crate) fn register_session(
        &self,
        user_id: Snowflake,
        token_sha256: SessionTokenSha256,
        maximum_sessions_per_user: usize,
    ) -> Result<(SessionKey, mpsc::Receiver<SharedEvent>), TooManySessions> {
        let mut state = self.state();
        let live_sessions: Vec<(SessionKey, bool)> = state
            .keys_of_user(user_id)
            .into_iter()
            .filter_map(|key| {
                let entry = state.sessions.get(&key)?;
                entry
                    .sender
                    .is_some()
                    .then_some((key, entry.is_waiting_for_resume))
            })
            .collect();
        if live_sessions.len() >= maximum_sessions_per_user {
            let oldest_waiting_for_resume = live_sessions
                .iter()
                .filter(|(_, is_waiting_for_resume)| *is_waiting_for_resume)
                .map(|(key, _)| *key)
                .min_by_key(|key| key.0);
            let Some(evicted) = oldest_waiting_for_resume else {
                return Err(TooManySessions);
            };
            state.cut_off(evicted);
        }
        let (sender, receiver) = mpsc::channel(SESSION_EVENT_QUEUE_CAPACITY);
        let key = SessionKey(state.next_session_key);
        state.next_session_key += 1;
        state.sessions.insert(
            key,
            SessionEntry {
                user_id,
                token_sha256,
                guild_ids: HashSet::new(),
                sender: Some(sender),
                is_waiting_for_resume: false,
            },
        );
        state.user_sessions.entry(user_id).or_default().insert(key);
        state.chosen_presences.entry(user_id).or_insert(None);
        Ok((key, receiver))
    }

    /// Subscribes the session to its user's guilds. When this is the user's first session,
    /// announces their presence to those guilds, unless they are invisible.
    pub(crate) fn activate_session(&self, key: SessionKey, guild_ids: &[Snowflake]) {
        let mut state = self.state();
        let Some(entry) = state.sessions.get_mut(&key) else {
            return;
        };
        entry.guild_ids.extend(guild_ids.iter().copied());
        let user_id = entry.user_id;
        for guild_id in guild_ids {
            state
                .guild_sessions
                .entry(*guild_id)
                .or_default()
                .insert(key);
        }
        if state.user_sessions.get(&user_id).map_or(0, HashSet::len) == 1
            && let Some(presence) = state.visible_presence_of(user_id)
        {
            state.publish_presence(user_id, guild_ids.iter().copied(), presence);
        }
    }

    /// Removes the session. When it was the user's last one, announces them offline to the
    /// guilds it was subscribed to (unless they were invisible), under the same lock, so a later
    /// "online" cannot be overtaken.
    pub(crate) fn unregister_session(&self, key: SessionKey) {
        let mut state = self.state();
        let Some(entry) = state.sessions.remove(&key) else {
            return;
        };
        for guild_id in &entry.guild_ids {
            if let Some(keys) = state.guild_sessions.get_mut(guild_id) {
                keys.remove(&key);
                if keys.is_empty() {
                    state.guild_sessions.remove(guild_id);
                }
            }
        }
        let was_last_session = state
            .user_sessions
            .get_mut(&entry.user_id)
            .is_some_and(|keys| {
                keys.remove(&key);
                keys.is_empty()
            });
        if was_last_session {
            state.user_sessions.remove(&entry.user_id);
            let was_visible = state.visible_presence_of(entry.user_id).is_some();
            state.chosen_presences.remove(&entry.user_id);
            if was_visible {
                state.publish_presence(entry.user_id, entry.guild_ids, offline(entry.user_id));
            }
            state.friend_ids.remove(&entry.user_id);
        }
    }

    /// Ends every live session opened with this token (logout), at once rather than at the next
    /// heartbeat.
    pub(crate) fn disconnect_token(&self, token_sha256: &SessionTokenSha256) {
        let mut state = self.state();
        let keys: Vec<SessionKey> = state
            .sessions
            .iter()
            .filter(|(_, entry)| entry.token_sha256 == *token_sha256)
            .map(|(key, _)| *key)
            .collect();
        for key in keys {
            state.cut_off(key);
        }
    }

    /// Ends every live session of `user_id` except those opened with `kept_token_sha256` (a
    /// password change keeps the device that made it).
    pub(crate) fn disconnect_user_except_token(
        &self,
        user_id: Snowflake,
        kept_token_sha256: &SessionTokenSha256,
    ) {
        let mut state = self.state();
        let keys: Vec<SessionKey> = state
            .keys_of_user(user_id)
            .into_iter()
            .filter(|key| {
                state
                    .sessions
                    .get(key)
                    .is_some_and(|entry| entry.token_sha256 != *kept_token_sha256)
            })
            .collect();
        for key in keys {
            state.cut_off(key);
        }
    }

    /// Records the status a connected user picked and tells their guilds what changed for them
    /// (an invisible user going offline, coming back, or a new status). Does nothing for a user
    /// without sessions (their next session reads it from the database) nor for a version older
    /// than or equal to the one applied.
    pub(crate) fn set_presence(&self, user_id: Snowflake, new_chosen: ChosenPresence) {
        let mut state = self.state();
        let Some(chosen) = state.chosen_presences.get_mut(&user_id) else {
            return;
        };
        if chosen
            .as_ref()
            .is_some_and(|applied| applied.version >= new_chosen.version)
        {
            return;
        }
        let seen_before = chosen
            .as_ref()
            .and_then(|applied| visible_presence(user_id, applied));
        let seen_after = visible_presence(user_id, &new_chosen);
        *chosen = Some(new_chosen);
        if seen_before == seen_after {
            return;
        }
        let guild_ids: HashSet<Snowflake> = state
            .keys_of_user(user_id)
            .into_iter()
            .filter_map(|key| state.sessions.get(&key))
            .filter(|entry| entry.sender.is_some())
            .flat_map(|entry| entry.guild_ids.iter().copied())
            .collect();
        let presence = seen_after.unwrap_or_else(|| offline(user_id));
        state.publish_presence(user_id, guild_ids, presence);
    }

    /// Records the friends of a user with a session, before `activate_session` announces them.
    pub(crate) fn set_friends(&self, user_id: Snowflake, friend_ids: &[Snowflake]) {
        let mut state = self.state();
        if state.user_sessions.contains_key(&user_id) {
            state
                .friend_ids
                .insert(user_id, friend_ids.iter().copied().collect());
        }
    }

    /// `a` and `b` became friends: each now sees the other's presence, starting with the current
    /// one (sent only if they are visible).
    pub(crate) fn link_friends(&self, first_user_id: Snowflake, second_user_id: Snowflake) {
        let (a, b) = (first_user_id, second_user_id);
        let mut state = self.state();
        for (user_id, friend_id) in [(a, b), (b, a)] {
            if let Some(ids) = state.friend_ids.get_mut(&user_id) {
                ids.insert(friend_id);
            }
        }
        for (viewer_id, user_id) in [(a, b), (b, a)] {
            if let Some(presence) = state.visible_presence_of(user_id)
                && let Some(event) = published(&GatewayEvent::PresenceUpdate(presence))
            {
                let keys = state.keys_of_user(viewer_id);
                state.send_to(keys, &event);
            }
        }
    }

    /// The two are no longer friends. Each sees the other go offline unless a guild they share
    /// keeps telling them, so a presence frozen at "online" never lingers.
    pub(crate) fn unlink_friends(&self, first_user_id: Snowflake, second_user_id: Snowflake) {
        let (a, b) = (first_user_id, second_user_id);
        let mut state = self.state();
        for (user_id, friend_id) in [(a, b), (b, a)] {
            if let Some(ids) = state.friend_ids.get_mut(&user_id) {
                ids.remove(&friend_id);
            }
        }
        if state.share_a_live_guild(a, b) {
            return;
        }
        for (viewer_id, user_id) in [(a, b), (b, a)] {
            if state.visible_presence_of(user_id).is_some()
                && let Some(event) = published(&GatewayEvent::PresenceUpdate(offline(user_id)))
            {
                let keys = state.keys_of_user(viewer_id);
                state.send_to(keys, &event);
            }
        }
    }

    /// What others see of `user_id` now: `None` when offline or invisible.
    pub(crate) fn visible_presence_of(&self, user_id: Snowflake) -> Option<Presence> {
        self.state().visible_presence_of(user_id)
    }

    /// Starts delivering `guild_id`'s events to every session of `user_id` (after joining it).
    pub(crate) fn subscribe_user_to_guild(&self, user_id: Snowflake, guild_id: Snowflake) {
        let mut state = self.state();
        for key in state.keys_of_user(user_id) {
            let is_live = state.sessions.get_mut(&key).is_some_and(|entry| {
                entry.guild_ids.insert(guild_id);
                entry.sender.is_some()
            });
            if is_live {
                state
                    .guild_sessions
                    .entry(guild_id)
                    .or_default()
                    .insert(key);
            }
        }
    }

    /// Stops delivering `guild_id`'s events to `user_id` (after leaving it).
    pub(crate) fn unsubscribe_user_from_guild(&self, user_id: Snowflake, guild_id: Snowflake) {
        let mut state = self.state();
        let keys = state.keys_of_user(user_id);
        for key in &keys {
            if let Some(entry) = state.sessions.get_mut(key) {
                entry.guild_ids.remove(&guild_id);
            }
        }
        if let Some(guild_keys) = state.guild_sessions.get_mut(&guild_id) {
            for key in keys {
                guild_keys.remove(&key);
            }
            if guild_keys.is_empty() {
                state.guild_sessions.remove(&guild_id);
            }
        }
    }

    /// Called by the session task when a socket attaches (`false`) or goes away (`true`).
    pub(crate) fn set_session_waiting_for_resume(
        &self,
        key: SessionKey,
        is_waiting_for_resume: bool,
    ) {
        if let Some(entry) = self.state().sessions.get_mut(&key) {
            entry.is_waiting_for_resume = is_waiting_for_resume;
        }
    }

    #[cfg(test)]
    pub(crate) fn count_live_sessions_waiting_for_resume(&self, user_id: Snowflake) -> usize {
        let state = self.state();
        state
            .keys_of_user(user_id)
            .iter()
            .filter_map(|key| state.sessions.get(key))
            .filter(|entry| entry.sender.is_some() && entry.is_waiting_for_resume)
            .count()
    }

    /// Whether the session is registered and not cut off: once false, it never turns true again.
    pub(crate) fn is_session_live(&self, key: SessionKey) -> bool {
        self.state()
            .sessions
            .get(&key)
            .is_some_and(|entry| entry.sender.is_some())
    }

    /// Delivers `event` to one session only: answers to that session's own voice requests.
    pub(crate) fn publish_to_session(&self, key: SessionKey, event: &GatewayEvent) {
        let Some(event) = published(event) else {
            return;
        };
        self.state().send_to([key], &event);
    }

    /// A permission, role, overwrite, membership or channel change committed in `guild_id` may
    /// change who may stay in its voice channels; the voice service re-checks them.
    pub(crate) fn note_guild_access_changed(&self, guild_id: Snowflake) {
        self.guilds_with_access_changes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(guild_id);
        // Stores a permit when nobody waits, so a change noted meanwhile is never missed.
        self.guild_access_changed.notify_one();
    }

    /// Someone joined or left the group `channel_id`: the voice service re-checks its call
    /// (ADR-0062).
    pub(crate) fn note_conversation_access_changed(&self, channel_id: Snowflake) {
        self.conversation_access_changes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .conversation_ids
            .insert(channel_id);
        self.guild_access_changed.notify_one();
    }

    /// A block, an ended friendship or request between two people: the voice service re-checks
    /// the calls of conversations holding both (ADR-0062).
    pub(crate) fn note_relationship_changed(&self, user_id: Snowflake, other_user_id: Snowflake) {
        self.conversation_access_changes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .relationship_pairs
            .insert((user_id, other_user_id));
        self.guild_access_changed.notify_one();
    }

    /// Waits until at least one guild, group or relationship had an access change, and takes
    /// them all.
    pub(crate) async fn next_access_changes(&self) -> AccessChanges {
        loop {
            let guild_ids = std::mem::take(
                &mut *self
                    .guilds_with_access_changes
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner),
            );
            let changes = AccessChanges {
                guild_ids,
                ..std::mem::take(
                    &mut *self
                        .conversation_access_changes
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner),
                )
            };
            if !changes.is_empty() {
                return changes;
            }
            self.guild_access_changed.notified().await;
        }
    }

    /// Serializes before taking the lock: a large event must not hold up every other publisher.
    pub(crate) fn publish_to_guild(&self, guild_id: Snowflake, event: &GatewayEvent) {
        let Some(event) = published(event) else {
            return;
        };
        let mut state = self.state();
        let keys = state.keys_of_recipients(&Recipients::Guild(guild_id));
        state.send_to(keys, &event);
    }

    /// Delivers `event`, serialized once, to the sessions of `guild_id` whose user is in
    /// `user_ids`: the members who can view a restricted channel (ADR-0015).
    pub(crate) fn publish_to_guild_members(
        &self,
        guild_id: Snowflake,
        user_ids: &HashSet<Snowflake>,
        event: &GatewayEvent,
    ) {
        let Some(event) = published(event) else {
            return;
        };
        let mut state = self.state();
        let keys = state.keys_of_recipients(&Recipients::GuildMembers(guild_id, user_ids));
        state.send_to(keys, &event);
    }

    /// Delivers `event` to `recipients`, except the sessions of `own_user_id` among them, which
    /// get `own_event` instead: the author's `MESSAGE_CREATE` carries the send's nonce, which no
    /// one else may see. Both are serialized once, before the lock, and sent under one lock, so
    /// no other event can reach the author between the two.
    pub(crate) fn publish_with_own_copy(
        &self,
        recipients: &Recipients<'_>,
        own_user_id: Snowflake,
        own_event: &GatewayEvent,
        event: &GatewayEvent,
    ) {
        let (Some(own_event), Some(event)) = (published(own_event), published(event)) else {
            return;
        };
        let mut state = self.state();
        let (own_keys, other_keys): (Vec<SessionKey>, Vec<SessionKey>) = state
            .keys_of_recipients(recipients)
            .into_iter()
            .partition(|key| {
                state
                    .sessions
                    .get(key)
                    .is_some_and(|entry| entry.user_id == own_user_id)
            });
        state.send_to(own_keys, &own_event);
        state.send_to(other_keys, &event);
    }

    /// The presence of every member of `guild_id` others can see online, invisible ones left out.
    pub(crate) fn visible_presences_of_guild(&self, guild_id: Snowflake) -> Vec<Presence> {
        let state = self.state();
        let user_ids: HashSet<Snowflake> = state
            .keys_of_guild(guild_id)
            .into_iter()
            .filter_map(|key| state.sessions.get(&key).map(|entry| entry.user_id))
            .collect();
        user_ids
            .into_iter()
            .filter_map(|user_id| state.visible_presence_of(user_id))
            .collect()
    }

    /// How many users of `guild_id` show as online (invisible ones left out), counted under the
    /// lock without copying a presence: an invite's preview needs only the number.
    pub(crate) fn visible_presence_count_of_guild(&self, guild_id: Snowflake) -> usize {
        let state = self.state();
        let user_ids: HashSet<Snowflake> = state
            .keys_of_guild(guild_id)
            .into_iter()
            .filter_map(|key| state.sessions.get(&key).map(|entry| entry.user_id))
            .collect();
        user_ids
            .into_iter()
            .filter(|user_id| {
                state
                    .chosen_presences
                    .get(user_id)
                    .and_then(Option::as_ref)
                    .is_some_and(|chosen| chosen.status != ChosenStatus::Invisible)
            })
            .count()
    }

    /// Users with at least one live session subscribed to `guild_id`, invisible ones included.
    pub(crate) fn online_user_ids_of_guild(&self, guild_id: Snowflake) -> HashSet<Snowflake> {
        let state = self.state();
        state
            .keys_of_guild(guild_id)
            .into_iter()
            .filter_map(|key| state.sessions.get(&key).map(|entry| entry.user_id))
            .collect()
    }

    /// Delivers `event` once to every session of `user_id` and of `guild_ids`, even where they
    /// overlap.
    pub(crate) fn publish_to_user_and_guilds(
        &self,
        user_id: Snowflake,
        guild_ids: &[Snowflake],
        event: &GatewayEvent,
    ) {
        let Some(event) = published(event) else {
            return;
        };
        let mut state = self.state();
        let friends: Vec<Snowflake> = state
            .friend_ids
            .get(&user_id)
            .map(|ids| ids.iter().copied().collect())
            .unwrap_or_default();
        // Friends too: a friend who shares no guild still shows this name (ADR-0025).
        let keys: HashSet<SessionKey> = state
            .keys_of_user(user_id)
            .into_iter()
            .chain(
                guild_ids
                    .iter()
                    .flat_map(|guild_id| state.keys_of_guild(*guild_id)),
            )
            .chain(
                friends
                    .into_iter()
                    .flat_map(|friend_id| state.keys_of_user(friend_id)),
            )
            .collect();
        state.send_to(keys, &event);
    }

    /// Delivers `event`, serialized once, to every session of `user_ids`: the participants of a
    /// direct-message conversation, which has no guild to fan out through.
    pub(crate) fn publish_to_users(&self, user_ids: &[Snowflake], event: &GatewayEvent) {
        let Some(event) = published(event) else {
            return;
        };
        let mut state = self.state();
        let keys = state.keys_of_recipients(&Recipients::Users(user_ids));
        state.send_to(keys, &event);
    }

    pub(crate) fn publish_to_user(&self, user_id: Snowflake, event: &GatewayEvent) {
        let Some(event) = published(event) else {
            return;
        };
        let mut state = self.state();
        let keys = state.keys_of_user(user_id);
        state.send_to(keys, &event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUILD: Snowflake = Snowflake::from_raw(10);
    const ALICE: Snowflake = Snowflake::from_raw(1);
    const BOB: Snowflake = Snowflake::from_raw(2);
    const TOKEN_A: SessionTokenSha256 = [1; 32];
    const TOKEN_B: SessionTokenSha256 = [2; 32];
    const NO_CAP: usize = 100;

    fn typing() -> GatewayEvent {
        GatewayEvent::TypingStart {
            guild_id: Some(GUILD),
            channel_id: Snowflake::from_raw(11),
            user_id: ALICE,
        }
    }

    fn chosen(status: ChosenStatus, custom_status: Option<String>, version: u64) -> ChosenPresence {
        ChosenPresence {
            status,
            custom_status,
            version,
        }
    }

    fn drain(events: &mut mpsc::Receiver<SharedEvent>) -> Vec<String> {
        let mut received = Vec::new();
        while let Ok(event) = events.try_recv() {
            received.push(event.payload_json.to_string());
        }
        received
    }

    /// Alice and Bob online as friends, each subscribed to `guild_ids`, with nothing queued.
    fn online_friends(hub: &EventHub, guild_ids: &[Snowflake]) -> [mpsc::Receiver<SharedEvent>; 2] {
        [(ALICE, TOKEN_A, BOB), (BOB, TOKEN_B, ALICE)].map(|(user_id, token, friend_id)| {
            let (key, mut events) = hub.register_session(user_id, token, NO_CAP).unwrap();
            hub.set_presence(user_id, chosen(ChosenStatus::Online, None, 1));
            hub.set_friends(user_id, &[friend_id]);
            hub.activate_session(key, guild_ids);
            drain(&mut events);
            events
        })
    }

    #[test]
    fn friends_without_a_shared_guild_see_names_and_presence_until_unlinked() {
        let hub = EventHub::default();
        let [mut alice_events, mut bob_events] = online_friends(&hub, &[]);
        drain(&mut alice_events);

        hub.publish_to_user_and_guilds(ALICE, &[], &typing());
        hub.set_presence(ALICE, chosen(ChosenStatus::Idle, None, 2));
        let while_friends = drain(&mut bob_events);
        // Alice hears of her own update too.
        drain(&mut alice_events);
        hub.unlink_friends(ALICE, BOB);
        let at_unlink = (drain(&mut alice_events), drain(&mut bob_events));
        hub.set_presence(ALICE, chosen(ChosenStatus::DoNotDisturb, None, 3));
        let after_unlink = drain(&mut bob_events);

        assert_eq!(while_friends.len(), 2, "{while_friends:?}");
        for offline_announcements in [at_unlink.0, at_unlink.1] {
            assert!(
                matches!(offline_announcements.as_slice(), [one] if one.contains("offline")),
                "{offline_announcements:?}"
            );
        }
        assert_eq!(after_unlink, Vec::<String>::new());
    }

    #[test]
    fn unlinking_friends_who_share_a_guild_announces_nothing() {
        let hub = EventHub::default();
        let [mut alice_events, mut bob_events] = online_friends(&hub, &[GUILD]);
        drain(&mut alice_events);
        hub.unlink_friends(ALICE, BOB);
        assert_eq!(drain(&mut alice_events), Vec::<String>::new());
        assert_eq!(drain(&mut bob_events), Vec::<String>::new());
    }

    #[test]
    fn guild_events_reach_subscribed_sessions_only() {
        let hub = EventHub::default();
        let (alice_key, mut alice_events) = hub.register_session(ALICE, TOKEN_A, NO_CAP).unwrap();
        hub.activate_session(alice_key, &[GUILD]);
        let (bob_key, mut bob_events) = hub.register_session(BOB, TOKEN_B, NO_CAP).unwrap();
        hub.activate_session(bob_key, &[]);
        drain(&mut alice_events);

        hub.publish_to_guild(GUILD, &typing());
        assert_eq!(drain(&mut alice_events).len(), 1);
        assert_eq!(
            drain(&mut bob_events),
            Vec::<String>::new(),
            "bob is not in the guild"
        );

        hub.subscribe_user_to_guild(BOB, GUILD);
        hub.publish_to_guild(GUILD, &typing());
        assert_eq!(drain(&mut bob_events).len(), 1);
        hub.unsubscribe_user_from_guild(BOB, GUILD);
        hub.publish_to_guild(GUILD, &typing());
        assert_eq!(drain(&mut bob_events), Vec::<String>::new());
    }

    #[test]
    fn restricted_events_reach_only_the_listed_members_of_the_guild() {
        let hub = EventHub::default();
        let (alice_key, mut alice_events) = hub.register_session(ALICE, TOKEN_A, NO_CAP).unwrap();
        hub.activate_session(alice_key, &[GUILD]);
        let (bob_key, mut bob_events) = hub.register_session(BOB, TOKEN_B, NO_CAP).unwrap();
        hub.activate_session(bob_key, &[GUILD]);
        drain(&mut alice_events);
        drain(&mut bob_events);
        assert_eq!(
            hub.online_user_ids_of_guild(GUILD),
            HashSet::from([ALICE, BOB])
        );

        hub.publish_to_guild_members(GUILD, &HashSet::from([ALICE]), &typing());
        assert_eq!(drain(&mut alice_events).len(), 1);
        assert_eq!(drain(&mut bob_events), Vec::<String>::new());
        hub.publish_to_guild_members(Snowflake::from_raw(99), &HashSet::from([ALICE]), &typing());
        assert_eq!(
            drain(&mut alice_events),
            Vec::<String>::new(),
            "only sessions subscribed to that guild"
        );
    }

    #[test]
    fn an_own_copy_reaches_only_its_users_sessions_among_the_recipients() {
        let hub = EventHub::default();
        let (alice_key, mut alice_events) = hub.register_session(ALICE, TOKEN_A, NO_CAP).unwrap();
        hub.activate_session(alice_key, &[GUILD]);
        let (bob_key, mut bob_events) = hub.register_session(BOB, TOKEN_B, NO_CAP).unwrap();
        hub.activate_session(bob_key, &[GUILD]);
        drain(&mut alice_events);
        drain(&mut bob_events);
        let own = GatewayEvent::TypingStart {
            guild_id: None,
            channel_id: Snowflake::from_raw(12),
            user_id: ALICE,
        };
        let shared = serde_json::to_string(&typing()).unwrap();
        let own_json = serde_json::to_string(&own).unwrap();
        let viewers = HashSet::from([ALICE, BOB]);
        for recipients in [
            Recipients::Guild(GUILD),
            Recipients::GuildMembers(GUILD, &viewers),
            Recipients::Users(&[ALICE, BOB, ALICE]),
        ] {
            hub.publish_with_own_copy(&recipients, ALICE, &own, &typing());
            assert_eq!(
                drain(&mut alice_events),
                vec![own_json.clone()],
                "{recipients:?}"
            );
            assert_eq!(
                drain(&mut bob_events),
                vec![shared.clone()],
                "{recipients:?}"
            );
        }
        // Not among the recipients: no copy at all.
        hub.publish_with_own_copy(&Recipients::Users(&[BOB]), ALICE, &own, &typing());
        assert_eq!(drain(&mut alice_events), Vec::<String>::new());
        assert_eq!(drain(&mut bob_events), vec![shared]);
    }

    #[test]
    fn presence_goes_online_with_the_first_session_and_offline_with_the_last() {
        let hub = EventHub::default();
        let (watcher, mut watcher_events) = hub.register_session(BOB, TOKEN_B, NO_CAP).unwrap();
        hub.activate_session(watcher, &[GUILD]);
        drain(&mut watcher_events);

        let (first, _first_events) = hub.register_session(ALICE, TOKEN_A, NO_CAP).unwrap();
        hub.set_presence(ALICE, chosen(ChosenStatus::Online, None, 0));
        hub.activate_session(first, &[GUILD]);
        let (second, _second_events) = hub.register_session(ALICE, TOKEN_A, NO_CAP).unwrap();
        hub.activate_session(second, &[GUILD]);
        let online = drain(&mut watcher_events);
        assert_eq!(
            online.len(),
            1,
            "only the first session announces online: {online:?}"
        );
        assert!(online[0].contains("online"));

        hub.unregister_session(first);
        assert_eq!(drain(&mut watcher_events), Vec::<String>::new());
        assert!(hub.visible_presence_of(ALICE).is_some());
        hub.unregister_session(second);
        let offline = drain(&mut watcher_events);
        assert!(
            offline.len() == 1 && offline[0].contains("offline"),
            "{offline:?}"
        );
        assert_eq!(hub.visible_presence_of(ALICE), None);
    }

    #[test]
    fn a_presence_not_read_yet_is_shown_to_no_one() {
        let hub = EventHub::default();
        let (watcher, mut watcher_events) = hub.register_session(BOB, TOKEN_B, NO_CAP).unwrap();
        hub.activate_session(watcher, &[GUILD]);
        let (alice, _alice_events) = hub.register_session(ALICE, TOKEN_A, NO_CAP).unwrap();
        assert_eq!(hub.visible_presence_of(ALICE), None);
        hub.activate_session(alice, &[GUILD]);
        assert_eq!(drain(&mut watcher_events), Vec::<String>::new());
        hub.unregister_session(alice);
        assert_eq!(
            drain(&mut watcher_events),
            Vec::<String>::new(),
            "never announced, never taken back"
        );
    }

    #[test]
    fn invisible_users_look_offline_and_status_changes_reach_their_guilds() {
        let hub = EventHub::default();
        let (watcher, mut watcher_events) = hub.register_session(BOB, TOKEN_B, NO_CAP).unwrap();
        hub.activate_session(watcher, &[GUILD]);
        let (alice, _alice_events) = hub.register_session(ALICE, TOKEN_A, NO_CAP).unwrap();
        hub.set_presence(
            ALICE,
            chosen(ChosenStatus::Invisible, Some("Away".into()), 1),
        );
        hub.activate_session(alice, &[GUILD]);
        drain(&mut watcher_events);
        assert_eq!(hub.visible_presence_of(ALICE), None);
        assert!(
            hub.visible_presences_of_guild(GUILD)
                .iter()
                .all(|presence| presence.user_id != ALICE),
            "invisible users are left out of Ready"
        );
        assert!(
            hub.online_user_ids_of_guild(GUILD).contains(&ALICE),
            "invisible users still get resynchronised"
        );

        hub.set_presence(
            ALICE,
            chosen(ChosenStatus::DoNotDisturb, Some("Focus".into()), 2),
        );
        let shown = drain(&mut watcher_events);
        assert!(
            shown.len() == 1 && shown[0].contains("do_not_disturb") && shown[0].contains("Focus"),
            "{shown:?}"
        );
        hub.set_presence(
            ALICE,
            chosen(ChosenStatus::DoNotDisturb, Some("Focus".into()), 3),
        );
        assert_eq!(
            drain(&mut watcher_events),
            Vec::<String>::new(),
            "no change, no event"
        );

        hub.set_presence(
            ALICE,
            chosen(ChosenStatus::Invisible, Some("Focus".into()), 4),
        );
        let hidden = drain(&mut watcher_events);
        assert!(
            hidden.len() == 1 && hidden[0].contains("offline") && !hidden[0].contains("Focus"),
            "{hidden:?}"
        );
        // A slow identify read the pick from before going invisible: it must not reveal them.
        hub.set_presence(ALICE, chosen(ChosenStatus::Online, None, 3));
        assert_eq!(drain(&mut watcher_events), Vec::<String>::new());
        assert_eq!(hub.visible_presence_of(ALICE), None);
        hub.unregister_session(alice);
        assert_eq!(
            drain(&mut watcher_events),
            Vec::<String>::new(),
            "an invisible user leaving was already offline"
        );
        hub.set_presence(ALICE, chosen(ChosenStatus::Online, None, 5));
        assert_eq!(
            hub.visible_presence_of(ALICE),
            None,
            "no session, nothing kept"
        );
    }

    #[test]
    fn a_slow_session_is_cut_off_and_still_reports_offline_when_removed() {
        let hub = EventHub::default();
        let (watcher, mut watcher_events) = hub.register_session(BOB, TOKEN_B, NO_CAP).unwrap();
        hub.activate_session(watcher, &[GUILD]);
        let (slow, mut slow_events) = hub.register_session(ALICE, TOKEN_A, NO_CAP).unwrap();
        hub.set_presence(ALICE, chosen(ChosenStatus::Online, None, 0));
        hub.activate_session(slow, &[GUILD]);
        for _ in 0..=SESSION_EVENT_QUEUE_CAPACITY {
            hub.publish_to_guild(GUILD, &typing());
            drain(&mut watcher_events);
        }
        let mut received = 0;
        while slow_events.try_recv().is_ok() {
            received += 1;
        }
        assert!(received <= SESSION_EVENT_QUEUE_CAPACITY);
        assert!(matches!(
            slow_events.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));

        hub.unregister_session(slow);
        let offline = drain(&mut watcher_events);
        assert!(
            offline.iter().any(|event| event.contains("offline")),
            "{offline:?}"
        );
    }

    #[test]
    fn the_session_cap_is_atomic_and_logout_cuts_off_only_that_token() {
        let hub = EventHub::default();
        let (_, mut with_a) = hub.register_session(ALICE, TOKEN_A, 2).unwrap();
        let (_, mut with_b) = hub.register_session(ALICE, TOKEN_B, 2).unwrap();
        assert_eq!(
            hub.register_session(ALICE, TOKEN_A, 2).err(),
            Some(TooManySessions)
        );

        hub.disconnect_token(&TOKEN_A);
        assert!(matches!(
            with_a.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
        assert!(matches!(
            with_b.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
    }

    #[test]
    fn at_the_cap_the_oldest_session_waiting_for_resume_makes_room_and_attached_ones_never_do() {
        let hub = EventHub::default();
        let (first, mut first_events) = hub.register_session(ALICE, TOKEN_A, 3).unwrap();
        let (second, mut second_events) = hub.register_session(ALICE, TOKEN_A, 3).unwrap();
        let (_third, mut third_events) = hub.register_session(ALICE, TOKEN_A, 3).unwrap();
        assert_eq!(
            hub.register_session(ALICE, TOKEN_A, 3).err(),
            Some(TooManySessions),
            "attached or identifying sessions keep the hard cap"
        );

        hub.set_session_waiting_for_resume(second, true);
        hub.set_session_waiting_for_resume(first, true);
        let (_fourth, _) = hub.register_session(ALICE, TOKEN_A, 3).unwrap();
        assert!(matches!(
            first_events.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
        assert!(matches!(
            second_events.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));

        // The evicted session no longer counts, even before its task unregisters it.
        let (_fifth, _) = hub.register_session(ALICE, TOKEN_A, 3).unwrap();
        assert!(matches!(
            second_events.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
        assert_eq!(
            hub.register_session(ALICE, TOKEN_A, 3).err(),
            Some(TooManySessions)
        );
        assert!(matches!(
            third_events.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
    }

    #[test]
    fn a_direct_message_is_serialized_once_for_every_participant() {
        let hub = EventHub::default();
        let mut receivers = [(ALICE, TOKEN_A), (BOB, TOKEN_B), (ALICE, TOKEN_A)]
            .map(|(user_id, token)| hub.register_session(user_id, token, NO_CAP).unwrap().1);

        hub.publish_to_users(&[ALICE, BOB], &typing());
        let received: Vec<SharedEvent> = receivers
            .iter_mut()
            .map(|events| events.try_recv().unwrap())
            .collect();
        assert!(
            received
                .iter()
                .all(|event| Arc::ptr_eq(event, &received[0])),
            "every session shares the one serialization"
        );
        assert!(
            receivers
                .iter_mut()
                .all(|events| events.try_recv().is_err()),
            "each session receives it once"
        );
    }

    #[test]
    fn a_user_update_reaches_each_session_once_and_a_password_change_keeps_its_own_token() {
        const OTHER_GUILD: Snowflake = Snowflake::from_raw(20);
        const TOKEN_C: SessionTokenSha256 = [3; 32];
        let hub = EventHub::default();
        let (alice_key, mut alice_events) = hub.register_session(ALICE, TOKEN_A, NO_CAP).unwrap();
        hub.activate_session(alice_key, &[GUILD, OTHER_GUILD]);
        let (bob_key, mut bob_events) = hub.register_session(BOB, TOKEN_B, NO_CAP).unwrap();
        hub.activate_session(bob_key, &[GUILD, OTHER_GUILD]);
        let (other_alice_key, mut other_alice_events) =
            hub.register_session(ALICE, TOKEN_C, NO_CAP).unwrap();
        hub.activate_session(other_alice_key, &[]);
        drain(&mut alice_events);
        drain(&mut bob_events);
        drain(&mut other_alice_events);

        hub.publish_to_user_and_guilds(ALICE, &[GUILD, OTHER_GUILD], &typing());
        assert_eq!(drain(&mut alice_events).len(), 1);
        assert_eq!(drain(&mut bob_events).len(), 1);
        assert_eq!(drain(&mut other_alice_events).len(), 1);

        hub.disconnect_user_except_token(ALICE, &TOKEN_A);
        assert!(matches!(
            alice_events.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        assert!(matches!(
            other_alice_events.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
        assert!(matches!(
            bob_events.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
    }
}
