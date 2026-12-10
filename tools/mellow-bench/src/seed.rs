//! `seed`: a reproducible community on a fresh instance, within its rate limits.
//!
//! User 0 owns the main guild (every user is a member) and owns alone the other guilds, so its
//! `READY` is the heavy case; messages go to the main guild only, round robin over its channels
//! and over senders, so neither the per-channel nor the per-user limit is reached.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use tokio::sync::{Mutex, Semaphore};
use tokio::task::JoinSet;

use crate::instance::{SeededInstance, SeededUser, UserClient};

#[derive(Debug, clap::Args)]
pub struct SeedArguments {
    #[arg(long, default_value = "http://127.0.0.1:18090")]
    pub base_url: String,
    /// Accounts; user 0 is the heavy one, the others are members of the main guild.
    #[arg(long, default_value_t = 501)]
    pub users: usize,
    /// Text channels of the main guild (at most 50, the initial channels a guild may start with).
    #[arg(long, default_value_t = 50)]
    pub channels: usize,
    /// Guilds user 0 is in, the main one included; each has `channels` channels.
    #[arg(long, default_value_t = 28)]
    pub heavy_user_guilds: usize,
    #[arg(long, default_value_t = 30_000)]
    pub messages: usize,
    /// Messages per second: the per-channel limit (30 per 10 s) caps 50 channels at 150.
    #[arg(long, default_value_t = 140)]
    pub rate: u32,
    /// Reactions added to random messages, after the messages.
    #[arg(long, default_value_t = 600)]
    pub reactions: usize,
    #[arg(long, default_value = "bench-state.json")]
    pub out: PathBuf,
}

const PASSWORD: &str = "bench password, not secret";
const CONCURRENT_SIGN_UPS: usize = 16;
const MAXIMUM_REQUESTS_IN_FLIGHT: usize = 256;
const CHANNELS_PER_CATEGORY: usize = 10;
const SEARCH_TERM: &str = "release";
/// Words of the generated messages; "release" makes about a quarter of them match the search.
const WORDS: &[&str] = &[
    "release", "the", "server", "build", "tonight", "voice", "channel", "works", "again", "after",
    "update", "thanks", "for", "fixing", "it", "who", "wants", "to", "play", "later", "I", "think",
    "we", "should", "move", "this", "to", "another", "thread", "map", "looks", "great", "but",
    "lag", "spikes", "on", "my", "side", "maybe", "router", "anyway", "see", "you", "soon",
];
const REACTION_EMOJIS: &[&str] = &["👍", "😂", "❤️", "🎉", "👀"];

/// `SplitMix64`: reproducible messages without a random number crate.
#[derive(Debug, Clone)]
pub struct DeterministicRandom(u64);

impl DeterministicRandom {
    pub const fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    /// Uniform in `0..upper` (bias negligible for the small ranges used here).
    pub fn below(&mut self, upper: usize) -> usize {
        usize::try_from(self.next_u64() % upper as u64).unwrap_or(0)
    }
}

/// A chat-like line of 4 to 18 words, sometimes with a mention, a code span or an emoji.
pub fn generated_message_content(random: &mut DeterministicRandom, user_count: usize) -> String {
    let word_count = 4 + random.below(15);
    let mut words: Vec<String> = (0..word_count)
        .map(|_| WORDS[random.below(WORDS.len())].to_owned())
        .collect();
    match random.below(20) {
        0 => words.insert(
            0,
            format!("@{}", user_name(1 + random.below(user_count - 1))),
        ),
        1 => words.push("`cargo build --release`".to_owned()),
        2 => words.push("🎉".to_owned()),
        _ => {}
    }
    words.join(" ")
}

pub fn user_name(index: usize) -> String {
    format!("bench{index:04}")
}

pub async fn run(arguments: SeedArguments) -> Result<()> {
    if arguments.channels == 0 || arguments.channels > 50 || arguments.users < 2 {
        bail!("--channels must be 1 to 50 and --users at least 2");
    }
    let started_at = Instant::now();
    let users = sign_up_users(&arguments).await?;
    println!(
        "{} accounts signed up in {:.1} s",
        users.len(),
        started_at.elapsed().as_secs_f64()
    );

    let owner = UserClient::new(&arguments.base_url, 0, Some(users[0].token.clone()))?;
    let main_guild = create_guild(&owner, "Bench main", arguments.channels).await?;
    let main_guild_id = string_field(&main_guild, "id")?;
    let main_channel_ids = text_channel_ids(&main_guild)?;
    let invite = owner
        .exchange_retrying_rate_limits(
            Method::POST,
            &format!("guilds/{main_guild_id}/invites"),
            Some(&json!({"max_uses": null, "expires_in_seconds": null})),
        )
        .await?
        .json::<Value>()?;
    let invite_code = string_field(&invite, "code")?;
    join_main_guild(&arguments, &users, &invite_code).await?;
    println!("{} members joined the main guild", users.len() - 1);

    let mut heavy_user_guild_ids = Vec::new();
    for guild_number in 1..arguments.heavy_user_guilds {
        let guild = create_guild(
            &owner,
            &format!("Bench side {guild_number}"),
            arguments.channels,
        )
        .await?;
        heavy_user_guild_ids.push(string_field(&guild, "id")?);
    }
    println!("user 0 is in {} guilds", heavy_user_guild_ids.len() + 1);

    let instance = SeededInstance {
        base_url: arguments.base_url.clone(),
        password: PASSWORD.to_owned(),
        users,
        main_guild_id,
        main_channel_ids,
        heavy_user_guild_ids,
        search_term: SEARCH_TERM.to_owned(),
    };
    // Saved before the long part, so an interrupted seed still leaves usable accounts.
    instance.save(&arguments.out)?;

    let newest_message_ids = send_messages(&instance, arguments.messages, arguments.rate).await?;
    add_reactions(&instance, &newest_message_ids, arguments.reactions).await?;
    acknowledge_read_states(&instance, &newest_message_ids).await?;
    instance.save(&arguments.out)?;
    println!(
        "seeded in {:.0} s, state in {}",
        started_at.elapsed().as_secs_f64(),
        arguments.out.display()
    );
    Ok(())
}

async fn sign_up_users(arguments: &SeedArguments) -> Result<Vec<SeededUser>> {
    let permits = Arc::new(Semaphore::new(CONCURRENT_SIGN_UPS));
    let mut sign_ups = JoinSet::new();
    for index in 0..arguments.users {
        let permits = permits.clone();
        let base_url = arguments.base_url.clone();
        sign_ups.spawn(async move {
            let _permit = permits.acquire_owned().await?;
            let name = user_name(index);
            let client = UserClient::new(&base_url, index, None)?;
            let answer = client
                .exchange_retrying_rate_limits(
                    Method::POST,
                    "auth/register",
                    Some(&json!({
                        "username": name,
                        "email": format!("{name}@bench.invalid"),
                        "password": PASSWORD,
                        "device_name": "mellow-bench",
                    })),
                )
                .await?;
            if answer.status == StatusCode::CONFLICT {
                bail!("{name} exists already: seed a fresh instance (see the README)");
            }
            let session: Value = answer.json()?;
            let user = SeededUser {
                id: string_field(&session["user"], "id")?,
                name,
                token: string_field(&session, "token")?,
            };
            Ok::<_, anyhow::Error>((index, user))
        });
    }
    let mut users: Vec<Option<SeededUser>> = vec![None; arguments.users];
    while let Some(joined) = sign_ups.join_next().await {
        let (index, user) = joined??;
        users[index] = Some(user);
    }
    users
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .context("a sign-up did not finish")
}

async fn create_guild(owner: &UserClient, name: &str, channel_count: usize) -> Result<Value> {
    let categories: Vec<Value> = (0..channel_count.div_ceil(CHANNELS_PER_CATEGORY))
        .map(|category| {
            let channels: Vec<Value> = (category * CHANNELS_PER_CATEGORY
                ..((category + 1) * CHANNELS_PER_CATEGORY).min(channel_count))
                .map(|channel| {
                    json!({
                        "name": format!("channel-{channel:02}"),
                        "topic": format!("Topic of channel {channel}: talk about builds, maps and voice"),
                    })
                })
                .collect();
            json!({"name": format!("Category {category}"), "channels": channels})
        })
        .collect();
    owner
        .exchange_retrying_rate_limits(
            Method::POST,
            "guilds",
            Some(&json!({"name": name, "initial_categories": categories})),
        )
        .await?
        .json()
}

async fn join_main_guild(
    arguments: &SeedArguments,
    users: &[SeededUser],
    invite_code: &str,
) -> Result<()> {
    let permits = Arc::new(Semaphore::new(CONCURRENT_SIGN_UPS));
    let mut joins = JoinSet::new();
    for (index, user) in users.iter().enumerate().skip(1) {
        let permits = permits.clone();
        let client = UserClient::new(&arguments.base_url, index, Some(user.token.clone()))?;
        let path = format!("invites/{invite_code}");
        joins.spawn(async move {
            let _permit = permits.acquire_owned().await?;
            client
                .exchange_retrying_rate_limits(Method::POST, &path, None)
                .await?
                .json::<Value>()
                .map(|_| ())
        });
    }
    while let Some(joined) = joins.join_next().await {
        joined??;
    }
    Ok(())
}

/// Sends at a fixed rate (open loop), message `k` in channel `k % channels` by user
/// `1 + (k * 7) % (users - 1)`; returns the newest message id of each channel.
async fn send_messages(
    instance: &SeededInstance,
    message_count: usize,
    rate: u32,
) -> Result<Vec<Option<String>>> {
    let channel_count = instance.main_channel_ids.len();
    let clients = Arc::new(
        (0..instance.users.len())
            .map(|index| UserClient::for_seeded_user(instance, index))
            .collect::<Result<Vec<_>>>()?,
    );
    let newest_by_channel = Arc::new(Mutex::new(vec![None::<(u64, String)>; channel_count]));
    let permits = Arc::new(Semaphore::new(MAXIMUM_REQUESTS_IN_FLIGHT));
    let mut random = DeterministicRandom::new(0x4D45_4C4C_4F57);
    let mut ticker = tokio::time::interval(Duration::from_secs(1) / rate);
    let mut sends = JoinSet::new();
    let started_at = Instant::now();
    for message_number in 0..message_count {
        ticker.tick().await;
        let channel_index = message_number % channel_count;
        let sender_index = 1 + (message_number * 7) % (instance.users.len() - 1);
        let content = generated_message_content(&mut random, instance.users.len());
        let reply_to_id = if random.below(12) == 0 {
            newest_by_channel.lock().await[channel_index]
                .as_ref()
                .map(|(_, id)| id.clone())
        } else {
            None
        };
        let body = json!({"content": content, "reply_to_id": reply_to_id, "nonce": null});
        let path = format!(
            "channels/{}/messages",
            instance.main_channel_ids[channel_index]
        );
        let clients = clients.clone();
        let newest_by_channel = newest_by_channel.clone();
        let permit = permits.clone().acquire_owned().await?;
        sends.spawn(async move {
            let _permit = permit;
            let message: Value = clients[sender_index]
                .exchange_retrying_rate_limits(Method::POST, &path, Some(&body))
                .await?
                .json()?;
            let id = string_field(&message, "id")?;
            let numeric_id: u64 = id.parse()?;
            let mut newest = newest_by_channel.lock().await;
            if newest[channel_index]
                .as_ref()
                .is_none_or(|(newest_id, _)| *newest_id < numeric_id)
            {
                newest[channel_index] = Some((numeric_id, id));
            }
            Ok::<_, anyhow::Error>(())
        });
        // Collects finished sends as it goes, so errors surface early and the set stays small.
        while let Some(finished) = sends.try_join_next() {
            finished??;
        }
        if message_number > 0 && message_number % 5_000 == 0 {
            println!(
                "{message_number} messages in {:.0} s",
                started_at.elapsed().as_secs_f64()
            );
        }
    }
    while let Some(finished) = sends.join_next().await {
        finished??;
    }
    println!(
        "{message_count} messages in {:.0} s",
        started_at.elapsed().as_secs_f64()
    );
    let newest = newest_by_channel.lock().await;
    Ok(newest
        .iter()
        .map(|entry| entry.as_ref().map(|(_, id)| id.clone()))
        .collect())
}

/// Reactions on recent messages, by many users: the history pages then carry reaction summaries.
async fn add_reactions(
    instance: &SeededInstance,
    newest_message_ids: &[Option<String>],
    reaction_count: usize,
) -> Result<()> {
    // Reacting needs message ids: each channel's latest page gives 50 of them.
    let reader = UserClient::for_seeded_user(instance, 1)?;
    let mut message_ids_by_channel = Vec::new();
    for (channel_index, newest) in newest_message_ids.iter().enumerate() {
        if newest.is_none() {
            continue;
        }
        let channel_id = &instance.main_channel_ids[channel_index];
        let page: Vec<Value> = reader
            .exchange(
                Method::GET,
                &format!("channels/{channel_id}/messages?limit=50"),
                None,
                None,
            )
            .await?
            .json()?;
        let ids = page
            .iter()
            .map(|message| string_field(message, "id"))
            .collect::<Result<Vec<_>>>()?;
        message_ids_by_channel.push((channel_id.clone(), ids));
    }
    if message_ids_by_channel.is_empty() {
        return Ok(());
    }
    let mut random = DeterministicRandom::new(0x0052_4541_4354);
    // 60 per channel per 10 s and 20 per user per 10 s: 50 per second spread over all.
    let mut ticker = tokio::time::interval(Duration::from_millis(20));
    for reaction_number in 0..reaction_count {
        ticker.tick().await;
        let (channel_id, message_ids) =
            &message_ids_by_channel[reaction_number % message_ids_by_channel.len()];
        let message_id = &message_ids[random.below(message_ids.len())];
        let emoji = REACTION_EMOJIS[random.below(REACTION_EMOJIS.len())];
        let reactor_index = 1 + random.below(instance.users.len() - 1);
        let reactor = UserClient::for_seeded_user(instance, reactor_index)?;
        let answer = reactor
            .exchange_retrying_rate_limits(
                Method::PUT,
                &format!(
                    "channels/{channel_id}/messages/{message_id}/reactions/{}/@me",
                    percent_encoded(emoji)
                ),
                None,
            )
            .await?;
        if !answer.status.is_success() {
            bail!("reaction refused: HTTP {}", answer.status);
        }
    }
    println!("{reaction_count} reactions added");
    Ok(())
}

/// User 0 has read every channel of the main guild, user 1 the first ten: `READY` and
/// `read-states` then carry read states.
async fn acknowledge_read_states(
    instance: &SeededInstance,
    newest_message_ids: &[Option<String>],
) -> Result<()> {
    for (user_index, channel_limit) in [(0, newest_message_ids.len()), (1, 10)] {
        let client = UserClient::for_seeded_user(instance, user_index)?;
        for (channel_index, newest) in newest_message_ids.iter().enumerate().take(channel_limit) {
            let Some(message_id) = newest else { continue };
            let answer = client
                .exchange_retrying_rate_limits(
                    Method::PUT,
                    &format!(
                        "channels/{}/read-state",
                        instance.main_channel_ids[channel_index]
                    ),
                    Some(&json!({"last_read_message_id": message_id})),
                )
                .await?;
            if !answer.status.is_success() {
                bail!("read state refused: HTTP {}", answer.status);
            }
        }
    }
    Ok(())
}

pub fn percent_encoded(text: &str) -> String {
    use std::fmt::Write as _;
    text.bytes().fold(String::new(), |mut encoded, byte| {
        if byte.is_ascii_alphanumeric() {
            encoded.push(char::from(byte));
        } else {
            // Writing to a String cannot fail.
            let _ = write!(encoded, "%{byte:02X}");
        }
        encoded
    })
}

pub fn string_field(value: &Value, field: &str) -> Result<String> {
    value[field]
        .as_str()
        .map(str::to_owned)
        .with_context(|| format!("answer has no string `{field}`"))
}

/// The guild's text channels in their order (categories and voice channels left out).
pub fn text_channel_ids(guild: &Value) -> Result<Vec<String>> {
    guild["channels"]
        .as_array()
        .context("guild has no channels")?
        .iter()
        .filter(|channel| channel["kind"] == "text")
        .map(|channel| string_field(channel, "id"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_messages_are_reproducible_and_four_to_eighteen_words_and_one_extra() {
        let mut first = DeterministicRandom::new(7);
        let mut second = DeterministicRandom::new(7);
        for _ in 0..1_000 {
            let content = generated_message_content(&mut first, 500);
            assert_eq!(content, generated_message_content(&mut second, 500));
            let words = content.split(' ').count();
            // The code span `cargo build --release` counts as three words.
            assert!((4..=21).contains(&words), "{words} words: {content}");
        }
    }

    #[test]
    fn emoji_are_percent_encoded_for_paths() {
        assert_eq!(percent_encoded("👍"), "%F0%9F%91%8D");
        assert_eq!(percent_encoded("abc"), "abc");
    }
}
