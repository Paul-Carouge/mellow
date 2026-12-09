//! `fanout`: N identified gateway clients in the main guild while messages are sent at a fixed
//! rate (open loop: the schedule does not wait for answers, so latencies include queueing).
//! Each message carries `bench#<number>`; every client notes when its `MESSAGE_CREATE` arrives.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use futures_util::StreamExt as _;
use mellow_protocol::ClientFrame;
use reqwest::Method;
use serde_json::json;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_tungstenite::tungstenite::Message as WebSocketMessage;

use crate::gateway_client::{self, GatewaySocket, dispatch_type};
use crate::http_bench::{print_tally, spawn_history_flood};
use crate::instance::{SeededInstance, UserClient, open_connections};
use crate::server_process::{ProcessReport, ProcessWatch};
use crate::statistics::{LatencySummary, StatusCounts};

const MESSAGE_MARKER: &str = "bench#";
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(25);
const CONCURRENT_IDENTIFIES: usize = 64;
/// Time left after the last send for its deliveries.
const DRAIN_TIME: Duration = Duration::from_secs(3);

#[derive(Debug, clap::Args)]
pub struct FanoutArguments {
    #[arg(long, default_value = "bench-state.json")]
    pub state: PathBuf,
    /// Gateway clients, users 1 to N (0: sends only, nobody online).
    #[arg(long, default_value_t = 500)]
    pub sockets: usize,
    /// Messages per second, round robin over the main guild's channels.
    #[arg(long, default_value_t = 100)]
    pub rate: u32,
    #[arg(long, default_value_t = 15)]
    pub duration: u64,
    /// History readers in a closed loop during the sends (mixed load on the reader pool).
    #[arg(long, default_value_t = 0)]
    pub read_workers: usize,
    #[arg(long)]
    pub pid: Option<u32>,
}

/// When each message was sent and when its copies arrived, indexed by message number.
#[derive(Debug)]
struct DeliveryBook {
    started_at: Instant,
    sent_at_microseconds: Vec<AtomicU64>,
    copies_received: Vec<AtomicU32>,
    last_copy_at_microseconds: Vec<AtomicU64>,
}

impl DeliveryBook {
    fn new(message_count: usize) -> Self {
        Self {
            started_at: Instant::now(),
            sent_at_microseconds: (0..message_count).map(|_| AtomicU64::new(0)).collect(),
            copies_received: (0..message_count).map(|_| AtomicU32::new(0)).collect(),
            last_copy_at_microseconds: (0..message_count).map(|_| AtomicU64::new(0)).collect(),
        }
    }

    fn microseconds_now(&self) -> u64 {
        self.started_at.elapsed().as_micros() as u64
    }
}

/// What one client received during the run.
#[derive(Debug, Default)]
struct ReceiverTally {
    frames: u64,
    payload_bytes: u64,
    delivery_latencies: Vec<Duration>,
}

pub async fn run(arguments: FanoutArguments) -> Result<()> {
    let instance = Arc::new(SeededInstance::load(&arguments.state)?);
    if arguments.sockets >= instance.users.len() {
        bail!(
            "--sockets must be below the {} seeded users",
            instance.users.len()
        );
    }
    let message_count = arguments.rate as usize * arguments.duration as usize;
    let book = Arc::new(DeliveryBook::new(message_count));
    let is_running = Arc::new(AtomicBool::new(true));

    let identify_started_at = Instant::now();
    let sockets = identify_clients(&instance, arguments.sockets).await?;
    if arguments.sockets > 0 {
        println!(
            "{} clients ready in {:.1} s",
            sockets.len(),
            identify_started_at.elapsed().as_secs_f64()
        );
    }
    let mut receivers = JoinSet::new();
    for socket in sockets {
        receivers.spawn(receive_until_stopped(
            socket,
            book.clone(),
            is_running.clone(),
        ));
    }

    // Every sender's connection is open before the window, as with clients already online.
    let senders = Arc::new(
        (0..instance.users.len())
            .map(|index| UserClient::for_seeded_user(&instance, index))
            .collect::<Result<Vec<_>>>()?,
    );
    open_connections(&senders).await?;
    let readers = if arguments.read_workers > 0 {
        Some(
            spawn_history_flood(
                &instance,
                arguments.read_workers,
                Duration::ZERO,
                Duration::from_secs(arguments.duration),
            )
            .await?,
        )
    } else {
        None
    };
    let watch = ProcessWatch::start(arguments.pid)?;
    let (post_latencies, post_statuses) =
        send_at_fixed_rate(&instance, &senders, &book, message_count, arguments.rate).await?;
    let send_window = Duration::from_secs(arguments.duration);
    tokio::time::sleep(DRAIN_TIME).await;
    let server = watch.map(ProcessWatch::finish).transpose()?;
    is_running.store(false, Ordering::Relaxed);

    let mut received = ReceiverTally::default();
    while let Some(finished) = receivers.join_next().await {
        let tally = finished??;
        received.frames += tally.frames;
        received.payload_bytes += tally.payload_bytes;
        received.delivery_latencies.extend(tally.delivery_latencies);
    }
    println!(
        "fanout sockets={} rate={}/s duration={}s read_workers={}",
        arguments.sockets, arguments.rate, arguments.duration, arguments.read_workers
    );
    println!(
        "  POST statuses: {post_statuses} latency {}",
        LatencySummary::from_unsorted(post_latencies)
    );
    print_deliveries(&arguments, &book, received, server.as_ref(), message_count);
    if let Some(readers) = readers {
        let tally = readers.await??;
        print_tally(
            "  history readers during the sends",
            &tally,
            send_window,
            None,
        );
    }
    Ok(())
}

fn print_deliveries(
    arguments: &FanoutArguments,
    book: &DeliveryBook,
    received: ReceiverTally,
    server: Option<&ProcessReport>,
    message_count: usize,
) {
    if arguments.sockets > 0 {
        let (last_copy_latencies, incomplete) = last_copy_latencies(book, arguments.sockets);
        println!(
            "  delivery to the last client {} incomplete={incomplete}",
            LatencySummary::from_unsorted(last_copy_latencies)
        );
        let deliveries = received.delivery_latencies.len() as u64;
        println!(
            "  every delivery {}",
            LatencySummary::from_unsorted(received.delivery_latencies)
        );
        let seconds = arguments.duration as f64 + DRAIN_TIME.as_secs_f64();
        println!(
            "  frames out={:.0}/s payload={:.1} MB/s ({:.0} B/frame)",
            received.frames as f64 / seconds,
            received.payload_bytes as f64 / seconds / 1e6,
            received.payload_bytes as f64 / received.frames.max(1) as f64
        );
        if let Some(server) = server {
            println!(
                "  {server} cpu/delivered MESSAGE_CREATE (sends included)={:.1}us\n    per send: {}",
                server.cpu_microseconds_per(deliveries),
                server.kernel_counters_per(message_count as u64)
            );
        }
    } else if let Some(server) = server {
        println!(
            "  {server} cpu/send={:.0}us\n    per send: {}",
            server.cpu_microseconds_per(message_count as u64),
            server.kernel_counters_per(message_count as u64)
        );
    }
}

/// Users 1 to `count`, each from its own address, identified and past `READY`.
async fn identify_clients(instance: &SeededInstance, count: usize) -> Result<Vec<GatewaySocket>> {
    let server = instance.socket_address()?;
    let permits = Arc::new(Semaphore::new(CONCURRENT_IDENTIFIES));
    let mut identifies = JoinSet::new();
    for user_index in 1..=count {
        let token = instance.user(user_index)?.token.clone();
        let permits = permits.clone();
        identifies.spawn(async move {
            let _permit = permits.acquire_owned().await?;
            let (mut socket, _) = gateway_client::open(server, user_index).await?;
            gateway_client::hello_then_ready(&mut socket, &token).await?;
            Ok::<_, anyhow::Error>(socket)
        });
    }
    let mut sockets = Vec::with_capacity(count);
    while let Some(identified) = identifies.join_next().await {
        sockets.push(identified??);
    }
    Ok(sockets)
}

async fn receive_until_stopped(
    mut socket: GatewaySocket,
    book: Arc<DeliveryBook>,
    is_running: Arc<AtomicBool>,
) -> Result<ReceiverTally> {
    let mut tally = ReceiverTally::default();
    let mut heartbeat = tokio::time::interval(HEARTBEAT_INTERVAL);
    heartbeat.tick().await;
    let mut stop_check = tokio::time::interval(Duration::from_millis(100));
    loop {
        tokio::select! {
            message = socket.next() => {
                let Some(message) = message else { bail!("gateway closed during the run") };
                if let WebSocketMessage::Text(text) = message? {
                    tally.frames += 1;
                    tally.payload_bytes += text.len() as u64;
                    note_delivery(&book, text.as_str(), &mut tally);
                }
            }
            _ = heartbeat.tick() => {
                gateway_client::send_frame(&mut socket, &ClientFrame::Heartbeat).await?;
            }
            _ = stop_check.tick() => {
                if !is_running.load(Ordering::Relaxed) {
                    return Ok(tally);
                }
            }
        }
    }
}

fn note_delivery(book: &DeliveryBook, text: &str, tally: &mut ReceiverTally) {
    if dispatch_type(text) != Some("MESSAGE_CREATE") {
        return;
    }
    let Some(marker_at) = text.find(MESSAGE_MARKER) else {
        return;
    };
    let digits: String = text[marker_at + MESSAGE_MARKER.len()..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let Ok(message_number) = digits.parse::<usize>() else {
        return;
    };
    let Some(sent_at) = book.sent_at_microseconds.get(message_number) else {
        return;
    };
    let received_at = book.microseconds_now();
    let sent_at = sent_at.load(Ordering::Acquire);
    tally
        .delivery_latencies
        .push(Duration::from_micros(received_at.saturating_sub(sent_at)));
    book.copies_received[message_number].fetch_add(1, Ordering::Relaxed);
    book.last_copy_at_microseconds[message_number].fetch_max(received_at, Ordering::Relaxed);
}

/// Message `k` goes to channel `k % channels`, sent by user `1 + (k * 7) % (users - 1)`, so each
/// user sends about once every 3 s at 145 messages per second.
async fn send_at_fixed_rate(
    instance: &Arc<SeededInstance>,
    clients: &Arc<Vec<UserClient>>,
    book: &Arc<DeliveryBook>,
    message_count: usize,
    rate: u32,
) -> Result<(Vec<Duration>, StatusCounts)> {
    let run_marker = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since_epoch| since_epoch.as_millis());
    let mut ticker = tokio::time::interval(Duration::from_secs(1) / rate);
    let mut sends = JoinSet::new();
    for message_number in 0..message_count {
        ticker.tick().await;
        let channel_index = message_number % instance.main_channel_ids.len();
        let sender_index = 1 + (message_number * 7) % (instance.users.len() - 1);
        let path = format!(
            "channels/{}/messages",
            instance.main_channel_ids[channel_index]
        );
        let body = json!({
            "content": format!("fan-out {MESSAGE_MARKER}{message_number} lag spikes on my side"),
            "reply_to_id": null,
            // A nonce with every message, as the web client: the server looks it up under its send
            // lock. Unique per run, or the server would answer with an earlier run's message.
            "nonce": format!("bench-{run_marker}-{message_number}"),
        });
        book.sent_at_microseconds[message_number].store(book.microseconds_now(), Ordering::Release);
        let clients = clients.clone();
        sends.spawn(async move {
            clients[sender_index]
                .exchange(Method::POST, &path, Some(&body), None)
                .await
        });
    }
    let mut latencies = Vec::with_capacity(message_count);
    let mut statuses = StatusCounts::default();
    while let Some(finished) = sends.join_next().await {
        match finished? {
            Ok(exchange) => {
                latencies.push(exchange.latency);
                statuses.record(exchange.status.as_u16());
            }
            Err(_) => statuses.record(0),
        }
    }
    Ok((latencies, statuses))
}

/// For each message every client received, the time until the last copy arrived; and how many
/// messages some client never received.
fn last_copy_latencies(book: &DeliveryBook, client_count: usize) -> (Vec<Duration>, usize) {
    let mut latencies = Vec::new();
    let mut incomplete = 0;
    for message_number in 0..book.sent_at_microseconds.len() {
        let copies = book.copies_received[message_number].load(Ordering::Relaxed) as usize;
        if copies < client_count {
            incomplete += 1;
            continue;
        }
        let sent_at = book.sent_at_microseconds[message_number].load(Ordering::Relaxed);
        let last_at = book.last_copy_at_microseconds[message_number].load(Ordering::Relaxed);
        latencies.push(Duration::from_micros(last_at.saturating_sub(sent_at)));
    }
    (latencies, incomplete)
}
