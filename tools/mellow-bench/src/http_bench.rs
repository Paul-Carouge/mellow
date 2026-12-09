//! `bench`: closed-loop load on one REST route (N workers, each waiting for its answer before
//! the next request), with throughput, latency percentiles, bytes per answer and server CPU.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use reqwest::Method;
use serde_json::{Value, json};
use tokio::task::JoinSet;

use crate::instance::{BROWSER_ACCEPT_ENCODING, SeededInstance, UserClient, open_connections};
use crate::seed::{DeterministicRandom, string_field};
use crate::server_process::ProcessWatch;
use crate::statistics::{LatencySummary, StatusCounts};

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum RouteKind {
    /// `GET /channels/{id}/messages?limit=50`, a random channel of the main guild.
    History,
    /// The same, 300 messages back (`before=`).
    HistoryBefore,
    /// `GET /guilds/{main}`: 50 channels.
    Guild,
    /// `GET /guilds/{main}/members`: every member.
    Members,
    /// `GET /users/@me/read-states`.
    ReadStates,
    /// `GET /users/@me/guilds`.
    MyGuilds,
    /// `GET /users/@me`.
    CurrentUser,
    /// `POST /guilds/{main}/messages/search` for the seed's common word; users rotate per
    /// request (30 searches per 30 s per user).
    Search,
    /// `PUT /channels/{id}/read-state`; users rotate per request (30 per 10 s per user).
    Acknowledge,
    /// `GET /health`: one `SELECT 1`, the floor of a request.
    Health,
}

#[derive(Debug, clap::Args)]
pub struct BenchArguments {
    #[arg(long, value_enum)]
    pub kind: RouteKind,
    #[arg(long, default_value = "bench-state.json")]
    pub state: PathBuf,
    #[arg(long, default_value_t = 16)]
    pub workers: usize,
    /// Measured seconds, after the warm-up.
    #[arg(long, default_value_t = 8)]
    pub duration: u64,
    #[arg(long, default_value_t = 1)]
    pub warmup: u64,
    /// Sends `Accept-Encoding: gzip, deflate, br, zstd` as a browser does; without it the
    /// request carries none, as the desktop client's reqwest (no compression feature).
    #[arg(long)]
    pub gzip: bool,
    /// Every worker as this user (0 is the heavy one); by default worker `i` is user `i + 1`.
    #[arg(long)]
    pub user: Option<usize>,
    /// The server's process id, to read its CPU and memory in `/proc`.
    #[arg(long)]
    pub pid: Option<u32>,
}

/// What one worker saw during the measured window.
#[derive(Debug, Default)]
pub struct WorkerTally {
    pub latencies: Vec<Duration>,
    pub statuses: StatusCounts,
    pub body_bytes: u64,
    pub wire_bytes: u64,
    pub encoded_answers: u64,
}

impl WorkerTally {
    fn merge(&mut self, other: Self) {
        self.latencies.extend(other.latencies);
        self.statuses.merge(&other.statuses);
        self.body_bytes += other.body_bytes;
        self.wire_bytes += other.wire_bytes;
        self.encoded_answers += other.encoded_answers;
    }
}

/// Everything a request of a kind needs, fetched once before the run.
#[derive(Debug)]
struct RouteTargets {
    instance: SeededInstance,
    /// For `HistoryBefore`: a message about 300 back in each channel.
    deep_cursor_by_channel: Vec<String>,
    /// For `Acknowledge`: the newest message of each channel.
    newest_message_by_channel: Vec<String>,
    /// One client per user, for the kinds that rotate users.
    clients_by_user: Vec<UserClient>,
}

pub async fn run(arguments: BenchArguments) -> Result<()> {
    let instance = SeededInstance::load(&arguments.state)?;
    let targets = Arc::new(prepare_targets(instance, arguments.kind).await?);
    let tally = run_closed_loop(
        targets.clone(),
        arguments.kind,
        arguments.workers,
        arguments.user,
        arguments.gzip,
        Duration::from_secs(arguments.warmup),
        Duration::from_secs(arguments.duration),
        arguments.pid,
    )
    .await?;
    print_tally(
        &format!(
            "bench kind={:?} workers={} gzip={}",
            arguments.kind, arguments.workers, arguments.gzip
        ),
        &tally.0,
        tally.1,
        tally.2.as_ref(),
    );
    Ok(())
}

pub fn print_tally(
    title: &str,
    tally: &WorkerTally,
    measured: Duration,
    server: Option<&crate::server_process::ProcessReport>,
) {
    let answers = tally.latencies.len() as u64;
    let throughput = answers as f64 / measured.as_secs_f64();
    println!("{title}");
    println!(
        "  throughput={throughput:.0}/s statuses: {} latency {}",
        tally.statuses,
        LatencySummary::from_unsorted(tally.latencies.clone())
    );
    if answers > 0 {
        println!(
            "  body={:.0} B/answer wire={:.0} B/answer encoded={}/{}",
            tally.body_bytes as f64 / answers as f64,
            tally.wire_bytes as f64 / answers as f64,
            tally.encoded_answers,
            answers
        );
    }
    if let Some(server) = server {
        println!(
            "  {server} cpu/request={:.0}us\n    per request: {}",
            server.cpu_microseconds_per(answers),
            server.kernel_counters_per(answers)
        );
    }
}

async fn prepare_targets(instance: SeededInstance, kind: RouteKind) -> Result<RouteTargets> {
    let reader = UserClient::for_seeded_user(&instance, 1)?;
    let mut deep_cursor_by_channel = Vec::new();
    let mut newest_message_by_channel = Vec::new();
    if matches!(kind, RouteKind::HistoryBefore | RouteKind::Acknowledge) {
        for channel_id in &instance.main_channel_ids {
            let mut before: Option<String> = None;
            let pages = if kind == RouteKind::HistoryBefore {
                3
            } else {
                1
            };
            for page_number in 0..pages {
                let cursor = before
                    .as_ref()
                    .map(|id| format!("&before={id}"))
                    .unwrap_or_default();
                let page: Vec<Value> = reader
                    .exchange(
                        Method::GET,
                        &format!("channels/{channel_id}/messages?limit=100{cursor}"),
                        None,
                        None,
                    )
                    .await?
                    .json()?;
                if page_number == 0 {
                    // Pages run oldest to newest.
                    if let Some(newest) = page.last() {
                        newest_message_by_channel.push(string_field(newest, "id")?);
                    }
                }
                before = page
                    .first()
                    .map(|oldest| string_field(oldest, "id"))
                    .transpose()?;
            }
            deep_cursor_by_channel.push(before.context("a channel has no message: seed first")?);
        }
    }
    let clients_by_user = if matches!(kind, RouteKind::Search | RouteKind::Acknowledge) {
        (0..instance.users.len())
            .map(|index| UserClient::for_seeded_user(&instance, index))
            .collect::<Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    open_connections(&clients_by_user).await?;
    Ok(RouteTargets {
        instance,
        deep_cursor_by_channel,
        newest_message_by_channel,
        clients_by_user,
    })
}

/// Runs `workers` closed loops; returns what they saw in the measured window, its length, and
/// the server's CPU and memory over it.
#[allow(clippy::too_many_arguments)]
async fn run_closed_loop(
    targets: Arc<RouteTargets>,
    kind: RouteKind,
    workers: usize,
    fixed_user: Option<usize>,
    accepts_gzip: bool,
    warmup: Duration,
    measured: Duration,
    server_process_id: Option<u32>,
) -> Result<(
    WorkerTally,
    Duration,
    Option<crate::server_process::ProcessReport>,
)> {
    let started_at = Instant::now();
    let measuring_from = started_at + warmup;
    let measuring_until = measuring_from + measured;
    let rotation = Arc::new(AtomicU64::new(0));
    let mut loops = JoinSet::new();
    for worker_index in 0..workers {
        let user_index = fixed_user.unwrap_or((worker_index + 1) % targets.instance.users.len());
        let client = UserClient::for_seeded_user(&targets.instance, user_index)?;
        let targets = targets.clone();
        let rotation = rotation.clone();
        loops.spawn(async move {
            let mut random = DeterministicRandom::new(worker_index as u64 + 1);
            let mut tally = WorkerTally::default();
            loop {
                let now = Instant::now();
                if now >= measuring_until {
                    return Ok::<_, anyhow::Error>(tally);
                }
                let turn = rotation.fetch_add(1, Ordering::Relaxed) as usize;
                let (method, path, body, rotating_client) =
                    request_for(&targets, kind, &mut random, turn);
                let client_for_request = rotating_client.unwrap_or(&client);
                let encoding = accepts_gzip.then_some(BROWSER_ACCEPT_ENCODING);
                let exchange = client_for_request
                    .exchange(method, &path, body.as_ref(), encoding)
                    .await;
                if now < measuring_from {
                    continue;
                }
                match exchange {
                    Ok(exchange) => {
                        tally.latencies.push(exchange.latency);
                        tally.statuses.record(exchange.status.as_u16());
                        tally.body_bytes += exchange.body.len() as u64;
                        tally.wire_bytes += exchange.response_wire_bytes as u64;
                        tally.encoded_answers += u64::from(exchange.content_encoding.is_some());
                    }
                    Err(_) => tally.statuses.record(0),
                }
            }
        });
    }
    tokio::time::sleep_until(measuring_from.into()).await;
    let watch = ProcessWatch::start(server_process_id)?;
    tokio::time::sleep_until(measuring_until.into()).await;
    let server = watch.map(ProcessWatch::finish).transpose()?;
    let mut tally = WorkerTally::default();
    while let Some(finished) = loops.join_next().await {
        tally.merge(finished??);
    }
    Ok((tally, measured, server))
}

fn request_for<'a>(
    targets: &'a RouteTargets,
    kind: RouteKind,
    random: &mut DeterministicRandom,
    turn: usize,
) -> (Method, String, Option<Value>, Option<&'a UserClient>) {
    let instance = &targets.instance;
    let channel_index = random.below(instance.main_channel_ids.len());
    let channel_id = &instance.main_channel_ids[channel_index];
    let guild_id = &instance.main_guild_id;
    match kind {
        RouteKind::History => (
            Method::GET,
            format!("channels/{channel_id}/messages?limit=50"),
            None,
            None,
        ),
        RouteKind::HistoryBefore => (
            Method::GET,
            format!(
                "channels/{channel_id}/messages?limit=50&before={}",
                targets.deep_cursor_by_channel[channel_index]
            ),
            None,
            None,
        ),
        RouteKind::Guild => (Method::GET, format!("guilds/{guild_id}"), None, None),
        RouteKind::Members => (
            Method::GET,
            format!("guilds/{guild_id}/members"),
            None,
            None,
        ),
        RouteKind::ReadStates => (Method::GET, "users/@me/read-states".to_owned(), None, None),
        RouteKind::MyGuilds => (Method::GET, "users/@me/guilds".to_owned(), None, None),
        RouteKind::CurrentUser => (Method::GET, "users/@me".to_owned(), None, None),
        RouteKind::Health => (Method::GET, "health".to_owned(), None, None),
        RouteKind::Search => (
            Method::POST,
            format!("guilds/{guild_id}/messages/search"),
            Some(json!({"q": instance.search_term})),
            // Users 1.. only: user 0's budget stays for the other scenarios.
            Some(&targets.clients_by_user[1 + turn % (targets.clients_by_user.len() - 1)]),
        ),
        RouteKind::Acknowledge => (
            Method::PUT,
            format!("channels/{channel_id}/read-state"),
            Some(json!({"last_read_message_id": targets.newest_message_by_channel[channel_index]})),
            Some(&targets.clients_by_user[1 + turn % (targets.clients_by_user.len() - 1)]),
        ),
    }
}

/// History pages in a closed loop alongside another scenario (the mixed load of `fanout`).
pub async fn spawn_history_flood(
    instance: &SeededInstance,
    workers: usize,
    warmup: Duration,
    measured: Duration,
) -> Result<tokio::task::JoinHandle<Result<WorkerTally>>> {
    let targets = Arc::new(prepare_targets(instance.clone(), RouteKind::History).await?);
    Ok(tokio::spawn(async move {
        run_closed_loop(
            targets,
            RouteKind::History,
            workers,
            None,
            false,
            warmup,
            measured,
            None,
        )
        .await
        .map(|(tally, _, _)| tally)
    }))
}
