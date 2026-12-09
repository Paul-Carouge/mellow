//! In-memory fixed-window rate limiting for authentication (ARCHITECTURE.md §4.7).
//! shortcut: per process and lost on restart; fine for a single-node instance (ADR-0002).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Above this many tracked keys, expired windows are pruned.
const PRUNE_THRESHOLD_KEYS: usize = 10_000;
/// Hard ceiling: at it, the oldest address-keyed windows are evicted to make room, and past it
/// (with nothing left to evict) new keys are refused, so memory stays bounded whatever an
/// attacker sends. Keys are short and fixed-size (see `account_routes`), so this is a few
/// megabytes at most.
const MAXIMUM_TRACKED_KEYS: usize = 100_000;
/// Address-keyed windows evicted at once when the table is full, so the O(n) eviction scan runs
/// once per this many new keys rather than on every one.
const ADDRESS_WINDOWS_EVICTED_WHEN_FULL: usize = 1_000;
/// Pruning is O(n) under the lock; doing it at most this often keeps a full table cheap.
const MINIMUM_INTERVAL_BETWEEN_PRUNES: Duration = Duration::from_secs(1);
/// The eviction scan is O(n) under the lock too. A scan that frees a whole batch is amortised over
/// that many new keys; one that frees less (a table nearly full of per-account windows) runs at
/// most this often, so refusing new keys on such a table stays cheap.
const MINIMUM_INTERVAL_BETWEEN_SHORT_EVICTIONS: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RateLimit {
    pub(crate) maximum_events: u32,
    pub(crate) window: Duration,
}

/// Registration and login attempts per client address.
pub(crate) const AUTHENTICATION_ATTEMPTS_PER_ADDRESS: RateLimit = RateLimit {
    maximum_events: 20,
    window: Duration::from_secs(60),
};
/// Client addresses (/64s) of one IPv6 /48 that may start an authentication window per minute:
/// one /48 holds 65 536 /64 address keys, so without it a single site could fill the limiter's
/// table. It counts new address windows, not attempts, so one /64 over its own limit cannot lock
/// the other households or offices sharing its /48 out.
pub(crate) const AUTHENTICATING_ADDRESSES_PER_IPV6_SITE: RateLimit = RateLimit {
    maximum_events: 100,
    window: Duration::from_secs(60),
};
/// Login attempts on one account from one address: the brute-force limit.
pub(crate) const LOGIN_ATTEMPTS_PER_ACCOUNT_AND_ADDRESS: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_mins(15),
};
/// Login attempts on one account from all addresses: slows distributed credential stuffing.
/// Deliberately much higher than the per-address limit, so locking a victim out takes many
/// requests (OWASP: prefer throttling to hard lockout).
pub(crate) const LOGIN_ATTEMPTS_PER_ACCOUNT: RateLimit = RateLimit {
    maximum_events: 100,
    window: Duration::from_mins(15),
};

/// Current-password checks (password change, username change) per session: a stolen session must
/// not be able to guess the password quickly. Per session, not per user, so a thief cannot use up
/// the budget of the owner's own devices and keep them from changing the password.
pub(crate) const PASSWORD_CHECKS_PER_SESSION: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_mins(15),
};
/// Current-password checks per user, across all sessions. Only checks a session's own budget
/// allowed count here, so one session cannot fill it alone.
pub(crate) const PASSWORD_CHECKS_PER_USER: RateLimit = RateLimit {
    maximum_events: 50,
    window: Duration::from_mins(15),
};
/// Username and display name changes per session: each one is fanned out to every shared guild.
/// Per session, so a stolen session cannot use up the owner's budget.
pub(crate) const PROFILE_WRITES_PER_SESSION: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_secs(60),
};
/// Username and display name changes per user, across all sessions, so an account cannot multiply
/// the fan-out by opening sessions. Only changes a session's own budget allowed count here, so one
/// session cannot fill it alone.
pub(crate) const PROFILE_WRITES_PER_USER: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_secs(60),
};

/// Invite redemptions per client address: invite codes must not be guessable by brute force.
pub(crate) const INVITE_ATTEMPTS_PER_ADDRESS: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_secs(60),
};

/// Invite redemptions per user too: addresses are cheap (an IPv6 /48 holds 65 536 /64 keys), an
/// account on an instance much less so. Joining a few servers in a row stays fine.
pub(crate) const INVITE_ATTEMPTS_PER_USER: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_mins(10),
};

/// Guild, channel and invite writes per user, so quotas fill slowly and cheaply.
pub(crate) const GUILD_WRITES_PER_USER: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_secs(60),
};

/// Message writes (send, edit, delete) per user: a burst is fine, a flood is not.
pub(crate) const MESSAGE_WRITES_PER_USER: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_secs(10),
};
/// Sustained message writes per user, so one account cannot fill the disk over a day.
pub(crate) const MESSAGE_WRITES_PER_USER_PER_HOUR: RateLimit = RateLimit {
    maximum_events: 600,
    window: Duration::from_hours(1),
};
/// Messages per channel, whoever sends them (slows coordinated floods).
pub(crate) const MESSAGES_PER_CHANNEL: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_secs(10),
};
/// Reactions added or removed per user: cheap rows, but each one is fanned out to the channel.
pub(crate) const REACTION_WRITES_PER_USER: RateLimit = RateLimit {
    maximum_events: 20,
    window: Duration::from_secs(10),
};
/// Sustained reaction writes per user, so one account cannot grow the database without end.
pub(crate) const REACTION_WRITES_PER_USER_PER_HOUR: RateLimit = RateLimit {
    maximum_events: 1_200,
    window: Duration::from_hours(1),
};
/// Reaction writes per channel, whoever makes them (slows coordinated floods of events).
pub(crate) const REACTION_WRITES_PER_CHANNEL: RateLimit = RateLimit {
    maximum_events: 60,
    window: Duration::from_secs(10),
};
/// Read-state acknowledgements per user; clients send one per channel switch or scroll.
pub(crate) const READ_STATE_WRITES_PER_USER: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_secs(10),
};

/// Conversations opened per user: each one checks shared guilds and may create a channel.
pub(crate) const DIRECT_MESSAGE_OPENS_PER_USER: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_secs(60),
};
/// The daily ceiling behind it: every new conversation is a stored channel, kept for good.
pub(crate) const DIRECT_MESSAGE_OPENS_PER_USER_PER_DAY: RateLimit = RateLimit {
    maximum_events: 200,
    window: Duration::from_hours(24),
};

/// Group changes per user (ADR-0026): adding, removing, leaving and renaming.
pub(crate) const GROUP_CONVERSATION_WRITES_PER_USER: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_secs(60),
};
/// Calls started per user (ADR-0062): each posts a message and rings people.
pub(crate) const CALL_STARTS_PER_USER: RateLimit = RateLimit {
    maximum_events: 6,
    window: Duration::from_secs(60),
};
/// The hourly ceiling behind it.
pub(crate) const CALL_STARTS_PER_USER_PER_HOUR: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_hours(1),
};
/// Calls started per conversation (ADR-0062), whoever starts them: each rings its people.
pub(crate) const CALL_STARTS_PER_CONVERSATION: RateLimit = RateLimit {
    maximum_events: 3,
    window: Duration::from_secs(600),
};
/// Calls that ring one person from people who are not their friends (ADR-0062). Past it, such a
/// call still starts but stays silent on their devices, which the caller cannot tell.
pub(crate) const CALL_RINGS_RECEIVED_FROM_STRANGERS: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_secs(600),
};
/// Calls declined per user (ADR-0062).
pub(crate) const CALL_DECLINES_PER_USER: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_secs(60),
};
/// Friend requests per user (ADR-0025): each names a username, so this also bounds probing.
pub(crate) const FRIEND_REQUESTS_PER_USER: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_secs(60),
};
/// The daily ceiling behind it.
pub(crate) const FRIEND_REQUESTS_PER_USER_PER_DAY: RateLimit = RateLimit {
    maximum_events: 100,
    window: Duration::from_hours(24),
};
/// Name availability checks per user (ADR-0048): enough to check as someone types, too few to
/// list who is on the instance.
pub(crate) const NAME_AVAILABILITY_CHECKS_PER_USER: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_secs(60),
};
/// Accepting, refusing, removing, blocking and unblocking, per user.
pub(crate) const RELATIONSHIP_WRITES_PER_USER: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_secs(60),
};

/// Attachment uploads per user (ADR-0020): each one is up to the instance's file limit on disk.
pub(crate) const ATTACHMENT_UPLOADS_PER_USER: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_mins(1),
};
/// Avatar, banner, icon and emoji changes per user, together: each one decodes and encodes a picture (ADR-0021).
pub(crate) const PROFILE_IMAGE_WRITES_PER_USER: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_mins(10),
};
/// Avatar, banner and icon downloads per user: small, cached for good, many at once on a member list.
pub(crate) const PROFILE_IMAGE_DOWNLOADS_PER_USER: RateLimit = RateLimit {
    maximum_events: 1_200,
    window: Duration::from_mins(1),
};
/// "About me" and profile link saves (ADR-0050): each may queue fetches of five sites' icons.
pub(crate) const PROFILE_DETAILS_WRITES_PER_USER: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_mins(10),
};
/// Profile reads: one per profile opened, a few a minute in normal use.
pub(crate) const PROFILE_READS_PER_USER: RateLimit = RateLimit {
    maximum_events: 120,
    window: Duration::from_mins(1),
};
/// Starring and unstarring GIFs (ADR-0042): a few clicks a minute, never a script's loop.
pub(crate) const GIF_FAVOURITE_CHANGES_PER_USER: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_mins(1),
};

/// Attachment downloads per user: each one decrypts a whole file in memory (ADR-0020).
pub(crate) const ATTACHMENT_DOWNLOADS_PER_USER: RateLimit = RateLimit {
    maximum_events: 120,
    window: Duration::from_mins(1),
};
/// Link previews' site icons per user (ADR-0041): a few kilobytes each, one per card scrolled
/// past, so a busy channel's history does not spend the attachment downloads.
pub(crate) const LINK_PREVIEW_ICON_DOWNLOADS_PER_USER: RateLimit = RateLimit {
    maximum_events: 600,
    window: Duration::from_mins(1),
};
/// Sustained uploads per user, so one account cannot fill the disk over a day.
pub(crate) const ATTACHMENT_UPLOADS_PER_USER_PER_HOUR: RateLimit = RateLimit {
    maximum_events: 100,
    window: Duration::from_hours(1),
};

/// Purges per user (ADR-0068): each deletes up to 500 messages, so a few a minute is plenty.
pub(crate) const MESSAGE_PURGES_PER_USER: RateLimit = RateLimit {
    maximum_events: 5,
    window: Duration::from_secs(60),
};
/// Purge previews per user: the dialog asks again as its filters change, debounced.
pub(crate) const MESSAGE_PURGE_PREVIEWS_PER_USER: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_secs(30),
};

/// Message searches per user: each scans the index, so type-ahead must be debounced (ADR-0029).
pub(crate) const MESSAGE_SEARCHES_PER_USER: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_secs(30),
};

/// Typing indicators per user; clients send one every few seconds while typing.
pub(crate) const TYPING_INDICATORS_PER_USER: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_secs(10),
};

/// Voice joins per user (ADR-0030): each builds a WebRTC session and tells the channel's viewers.
pub(crate) const VOICE_JOINS_PER_USER: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_secs(60),
};

/// Soundboard requests per user (ADR-0032), above the 2 s between sounds the voice service
/// enforces: each request reads the database before that check can pass.
pub(crate) const VOICE_SOUND_REQUESTS_PER_USER: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_secs(10),
};

/// Soundboard uploads per user (ADR-0032).
pub(crate) const SOUND_UPLOADS_PER_USER: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_mins(10),
};

/// Sound downloads per user (ADR-0032): up to about 488 KB each, kept by clients once loaded.
pub(crate) const SOUND_DOWNLOADS_PER_USER: RateLimit = RateLimit {
    maximum_events: 120,
    window: Duration::from_mins(1),
};

/// Mute and deafen changes per user, each told to the channel's viewers.
pub(crate) const VOICE_STATE_CHANGES_PER_USER: RateLimit = RateLimit {
    maximum_events: 20,
    window: Duration::from_secs(10),
};

/// Camera lists per user (`voice_video_watch`, ADR-0035): clients send one per layout change,
/// coalesced, so this only stops a flood of slot and layer changes in the media loop.
pub(crate) const VOICE_VIDEO_WATCH_CHANGES_PER_USER: RateLimit = RateLimit {
    maximum_events: 30,
    window: Duration::from_secs(10),
};

/// Gateway WebSocket openings per client address (each holds a socket for up to 10 s unidentified).
pub(crate) const GATEWAY_CONNECTIONS_PER_ADDRESS: RateLimit = RateLimit {
    maximum_events: 10,
    window: Duration::from_secs(10),
};

#[derive(Debug, Default)]
pub(crate) struct RateLimiter {
    state: Mutex<LimiterState>,
}

#[derive(Debug, Default)]
struct LimiterState {
    windows: HashMap<String, Window>,
    last_pruned_at: Option<Instant>,
    /// When the last eviction scan freed less than a full batch.
    last_short_eviction_at: Option<Instant>,
    #[cfg(test)]
    eviction_scans: usize,
}

/// Whether a full table may evict a window before it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Eviction {
    /// Keyed by a client address or site only: addresses are cheap for an attacker, so a flood of
    /// them must not lock everyone else out. Evicting one only forgives that address its count.
    AllowedWhenFull,
    /// Per-account or per-user: evicting one would hand an attacker a fresh brute-force budget.
    Never,
}

#[derive(Debug, Clone, Copy)]
struct Window {
    started_at: Instant,
    length: Duration,
    events: u32,
    eviction: Eviction,
}

impl Window {
    fn has_ended(&self, now: Instant) -> bool {
        now.duration_since(self.started_at) >= self.length
    }
}

impl RateLimiter {
    /// Records one event for `key` and returns whether it is still within `limit`. Counting
    /// happens before the guarded work, so concurrent requests cannot all slip under the limit.
    /// The window is kept until it ends, whatever floods the table.
    pub(crate) fn record_event(&self, key: &str, limit: RateLimit, now: Instant) -> bool {
        self.record(key, limit, now, Eviction::Never)
    }

    /// As [`Self::record_event`], for a key made of a client address only: when the table is full,
    /// the oldest address and site windows are evicted to make room for new keys. An address
    /// without a live window must first get one event of its site's `site_limit` (when `site_key`
    /// is given). So the site limit counts the address windows a site opens, not its attempts: one
    /// address over its own limit cannot use up the site's budget and lock its neighbours out.
    pub(crate) fn record_address_event_within_site(
        &self,
        address_key: &str,
        address_limit: RateLimit,
        site_key: Option<&str>,
        site_limit: RateLimit,
        now: Instant,
    ) -> bool {
        let mut state = self.lock();
        let has_live_address_window = state
            .windows
            .get(address_key)
            .is_some_and(|window| !window.has_ended(now));
        if !has_live_address_window
            && let Some(site_key) = site_key
            && !state.record(site_key, site_limit, now, Eviction::AllowedWhenFull)
        {
            return false;
        }
        state.record(address_key, address_limit, now, Eviction::AllowedWhenFull)
    }

    fn record(&self, key: &str, limit: RateLimit, now: Instant, eviction: Eviction) -> bool {
        self.lock().record(key, limit, now, eviction)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, LimiterState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
impl RateLimiter {
    fn record_address_event(&self, key: &str, limit: RateLimit, now: Instant) -> bool {
        self.record(key, limit, now, Eviction::AllowedWhenFull)
    }

    pub(crate) fn tracked_key_count(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .windows
            .len()
    }

    fn eviction_scan_count(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .eviction_scans
    }
}

impl LimiterState {
    fn record(&mut self, key: &str, limit: RateLimit, now: Instant, eviction: Eviction) -> bool {
        if !self.windows.contains_key(key) && !self.make_room(now) {
            return false;
        }
        let new_window = Window {
            started_at: now,
            length: limit.window,
            events: 0,
            eviction,
        };
        let window = self.windows.entry(key.to_owned()).or_insert(new_window);
        if window.has_ended(now) {
            *window = new_window;
        }
        window.events = window.events.saturating_add(1);
        window.events <= limit.maximum_events
    }

    /// Returns whether a new key may be tracked.
    fn make_room(&mut self, now: Instant) -> bool {
        let may_prune = self
            .last_pruned_at
            .is_none_or(|last| now.duration_since(last) >= MINIMUM_INTERVAL_BETWEEN_PRUNES);
        if self.windows.len() >= PRUNE_THRESHOLD_KEYS && may_prune {
            // Each window expires on its own length, so short address windows never evict
            // longer per-account ones.
            self.windows.retain(|_, window| !window.has_ended(now));
            self.last_pruned_at = Some(now);
        }
        let may_evict = self.last_short_eviction_at.is_none_or(|last| {
            now.duration_since(last) >= MINIMUM_INTERVAL_BETWEEN_SHORT_EVICTIONS
        });
        if self.windows.len() >= MAXIMUM_TRACKED_KEYS
            && may_evict
            && self.evict_oldest_address_windows() < ADDRESS_WINDOWS_EVICTED_WHEN_FULL
        {
            self.last_short_eviction_at = Some(now);
        }
        self.windows.len() < MAXIMUM_TRACKED_KEYS
    }

    /// Evicts up to [`ADDRESS_WINDOWS_EVICTED_WHEN_FULL`] address-keyed windows, oldest first
    /// (ended ones are the oldest), and returns how many went. Per-account windows are never evicted.
    fn evict_oldest_address_windows(&mut self) -> usize {
        #[cfg(test)]
        {
            self.eviction_scans += 1;
        }
        let mut address_window_starts: Vec<Instant> = self
            .windows
            .values()
            .filter(|window| window.eviction == Eviction::AllowedWhenFull)
            .map(|window| window.started_at)
            .collect();
        let eviction_count = ADDRESS_WINDOWS_EVICTED_WHEN_FULL.min(address_window_starts.len());
        let Some(last_evicted_index) = eviction_count.checked_sub(1) else {
            return 0;
        };
        let (_, &mut newest_evicted_start, _) =
            address_window_starts.select_nth_unstable(last_evicted_index);
        // Windows started at the same instant as the cut-off go too: a few more than the batch.
        let count_before = self.windows.len();
        self.windows.retain(|_, window| {
            window.eviction == Eviction::Never || window.started_at > newest_evicted_start
        });
        count_before - self.windows.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: RateLimit = RateLimit {
        maximum_events: 2,
        window: Duration::from_secs(60),
    };
    const LONG: RateLimit = RateLimit {
        maximum_events: 1,
        window: Duration::from_mins(15),
    };

    #[test]
    fn events_beyond_the_limit_are_refused_until_the_window_ends() {
        let limiter = RateLimiter::default();
        let start = Instant::now();
        assert!(limiter.record_event("ip:1", SHORT, start));
        assert!(limiter.record_event("ip:1", SHORT, start));
        assert!(!limiter.record_event("ip:1", SHORT, start + Duration::from_secs(59)));
        assert!(
            limiter.record_event("ip:2", SHORT, start),
            "keys are independent"
        );
        assert!(limiter.record_event("ip:1", SHORT, start + SHORT.window));
    }

    #[test]
    fn pruning_keeps_each_window_for_its_own_length() {
        let limiter = RateLimiter::default();
        let start = Instant::now();
        assert!(limiter.record_event("account", LONG, start));
        for index in 0..PRUNE_THRESHOLD_KEYS {
            limiter.record_event(&format!("ip:{index}"), SHORT, start);
        }
        // Two minutes later the short windows have ended and a prune runs; the long one must survive.
        let later = start + Duration::from_secs(120);
        assert!(limiter.record_event("ip:new", SHORT, later));
        assert!(
            !limiter.record_event("account", LONG, later),
            "account window was pruned too early"
        );
    }

    #[test]
    fn new_keys_are_refused_once_the_table_is_full_of_live_account_windows() {
        let limiter = RateLimiter::default();
        let start = Instant::now();
        for index in 0..MAXIMUM_TRACKED_KEYS {
            assert!(limiter.record_event(&format!("login:{index}"), LONG, start));
        }
        assert!(!limiter.record_event("login:one-too-many", LONG, start));
        assert!(!limiter.record_address_event("ip:one-too-many", LONG, start));
        assert!(
            !limiter.record_event("login:0", LONG, start),
            "existing keys still count"
        );
    }

    #[test]
    fn a_refused_new_key_does_not_rescan_a_full_table_until_the_interval_has_passed() {
        let limiter = RateLimiter::default();
        let start = Instant::now();
        for index in 0..MAXIMUM_TRACKED_KEYS {
            assert!(limiter.record_event(&format!("login:{index}"), LONG, start));
        }
        assert!(!limiter.record_address_event("ip:first", SHORT, start));
        assert_eq!(limiter.eviction_scan_count(), 1);
        for index in 0..10 {
            assert!(!limiter.record_address_event(&format!("ip:{index}"), SHORT, start));
        }
        assert_eq!(
            limiter.eviction_scan_count(),
            1,
            "a scan that freed nothing is not repeated within the interval"
        );
        let later = start + MINIMUM_INTERVAL_BETWEEN_SHORT_EVICTIONS;
        assert!(!limiter.record_address_event("ip:later", SHORT, later));
        assert_eq!(limiter.eviction_scan_count(), 2);
    }

    #[test]
    fn a_table_full_of_address_windows_evicts_the_oldest_ones_but_never_account_windows() {
        let limiter = RateLimiter::default();
        let start = Instant::now();
        assert!(limiter.record_event("login:victim", LONG, start));
        let mut flood_time = start;
        for index in 1..MAXIMUM_TRACKED_KEYS {
            flood_time += Duration::from_nanos(1);
            assert!(limiter.record_address_event(&format!("ip:{index}"), LONG, flood_time));
        }
        assert_eq!(limiter.tracked_key_count(), MAXIMUM_TRACKED_KEYS);

        let later = flood_time + Duration::from_secs(1);
        assert!(
            limiter.record_event("login:newcomer", LONG, later),
            "a full table of address windows must not refuse a new account key"
        );
        assert!(limiter.record_address_event("ip:newcomer", LONG, later));
        assert_eq!(
            limiter.tracked_key_count(),
            MAXIMUM_TRACKED_KEYS - ADDRESS_WINDOWS_EVICTED_WHEN_FULL + 2
        );
        assert!(
            !limiter.record_event("login:victim", LONG, later),
            "the oldest window is an account one and keeps its count"
        );
        assert!(
            limiter.record_address_event("ip:1", LONG, later),
            "the oldest address window was evicted, so its count starts again"
        );
        let newest = MAXIMUM_TRACKED_KEYS - 1;
        assert!(
            !limiter.record_address_event(&format!("ip:{newest}"), LONG, later),
            "the newest address window was kept"
        );
    }
}
