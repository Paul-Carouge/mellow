//! `ready`: time from `identify` to the end of `READY`, and its size raw and compressed; one user
//! repeatedly, or a storm of users identifying at once (as after a restart).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use tokio::sync::Barrier;
use tokio::task::JoinSet;

use crate::gateway_client::{self, deflate_alone_bytes, frame_operation, next_text};
use crate::instance::{SeededInstance, gzip_length};
use crate::server_process::ProcessWatch;
use crate::statistics::{LatencySummary, milliseconds};

#[derive(Debug, clap::Args)]
pub struct ReadyArguments {
    #[arg(long, default_value = "bench-state.json")]
    pub state: PathBuf,
    /// The user identifying repeatedly (0 is in every guild of the seed).
    #[arg(long, default_value_t = 0)]
    pub user: usize,
    #[arg(long, default_value_t = 5)]
    pub repeat: usize,
    /// Instead: users 1 to N connect, then all identify at the same moment.
    #[arg(long)]
    pub storm: Option<usize>,
    #[arg(long)]
    pub pid: Option<u32>,
}

/// Pause between repeated identifies of one user: its address may open 10 sockets per 10 s.
const PAUSE_BETWEEN_REPEATS: Duration = Duration::from_millis(1_100);

pub async fn run(arguments: ReadyArguments) -> Result<()> {
    let instance = SeededInstance::load(&arguments.state)?;
    match arguments.storm {
        Some(client_count) => run_storm(&instance, client_count, arguments.pid).await,
        None => run_repeated(&instance, arguments.user, arguments.repeat, arguments.pid).await,
    }
}

async fn run_repeated(
    instance: &SeededInstance,
    user_index: usize,
    repeat: usize,
    server_process_id: Option<u32>,
) -> Result<()> {
    let server = instance.socket_address()?;
    let token = instance.user(user_index)?.token.clone();
    let mut durations = Vec::new();
    let mut ready_text = String::new();
    let watch = ProcessWatch::start(server_process_id)?;
    for attempt in 0..repeat {
        if attempt > 0 {
            tokio::time::sleep(PAUSE_BETWEEN_REPEATS).await;
        }
        let (mut socket, _) = gateway_client::open(server, user_index).await?;
        let hello = next_text(&mut socket).await?;
        anyhow::ensure!(frame_operation(&hello) == Some("hello"), "no hello");
        let identified_at = Instant::now();
        gateway_client::identify(&mut socket, &token).await?;
        ready_text = gateway_client::wait_for_ready(&mut socket).await?;
        durations.push(identified_at.elapsed());
        socket.close(None).await?;
    }
    let server_report = watch.map(ProcessWatch::finish).transpose()?;
    let mut sorted = durations.clone();
    sorted.sort_unstable();
    println!("ready user={user_index} repeat={repeat}");
    println!(
        "  identify to READY: {} (each: {})",
        LatencySummary::from_unsorted(durations),
        sorted
            .iter()
            .map(|duration| format!("{:.1}", milliseconds(*duration)))
            .collect::<Vec<_>>()
            .join(" ")
    );
    print_ready_size(&ready_text);
    if let Some(report) = server_report {
        println!("  {report}");
    }
    Ok(())
}

pub fn print_ready_size(ready_text: &str) {
    let parsed: serde_json::Value = serde_json::from_str(ready_text).unwrap_or_default();
    let ready = &parsed["d"];
    let section_bytes =
        |field: &str| serde_json::to_string(&ready[field]).map_or(0, |text| text.len());
    println!(
        "  READY {} B, gzip-1 {} B, gzip-6 {} B, permessage-deflate {} B; guilds={} channels={} presences={} read_states={}",
        ready_text.len(),
        gzip_length(ready_text.as_bytes(), 1),
        gzip_length(ready_text.as_bytes(), 6),
        deflate_alone_bytes(ready_text.as_bytes()),
        ready["guilds"].as_array().map_or(0, Vec::len),
        ready["guilds"].as_array().map_or(0, |guilds| guilds
            .iter()
            .map(|guild| guild["channels"].as_array().map_or(0, Vec::len))
            .sum::<usize>()),
        ready["presences"].as_array().map_or(0, Vec::len),
        ready["read_states"].as_array().map_or(0, Vec::len),
    );
    println!(
        "  READY sections (B): guilds={} presences={} online_user_ids={} channel_unreads={} read_states={} user={} relationships={}",
        section_bytes("guilds"),
        section_bytes("presences"),
        section_bytes("online_user_ids"),
        section_bytes("channel_unreads"),
        section_bytes("read_states"),
        section_bytes("user"),
        section_bytes("relationships"),
    );
}

async fn run_storm(
    instance: &SeededInstance,
    client_count: usize,
    server_process_id: Option<u32>,
) -> Result<()> {
    anyhow::ensure!(
        client_count < instance.users.len(),
        "--storm must be below the {} seeded users",
        instance.users.len()
    );
    let server = instance.socket_address()?;
    let barrier = Arc::new(Barrier::new(client_count + 1));
    let mut clients = JoinSet::new();
    for user_index in 1..=client_count {
        let token = instance.user(user_index)?.token.clone();
        let barrier = barrier.clone();
        clients.spawn(async move {
            // Connected and greeted first, so the storm measures identify alone.
            let opened = async {
                let (mut socket, _) = gateway_client::open(server, user_index).await?;
                next_text(&mut socket).await?;
                Ok::<_, anyhow::Error>(socket)
            }
            .await;
            barrier.wait().await;
            let mut socket = opened?;
            let identified_at = Instant::now();
            gateway_client::identify(&mut socket, &token).await?;
            let ready_text = gateway_client::wait_for_ready(&mut socket).await?;
            let duration = identified_at.elapsed();
            // Held open until every client is ready, as real clients would stay.
            Ok::<_, anyhow::Error>((duration, ready_text.len(), socket))
        });
    }
    barrier.wait().await;
    let storm_started_at = Instant::now();
    let watch = ProcessWatch::start(server_process_id)?;
    let mut durations = Vec::new();
    let mut ready_bytes = 0;
    let mut sockets = Vec::new();
    let mut failures = 0;
    while let Some(finished) = clients.join_next().await {
        match finished? {
            Ok((duration, bytes, socket)) => {
                durations.push(duration);
                ready_bytes += bytes;
                sockets.push(socket);
            }
            Err(_) => failures += 1,
        }
    }
    let everyone_ready_after = storm_started_at.elapsed();
    let server_report = watch.map(ProcessWatch::finish).transpose()?;
    println!("ready storm clients={client_count}");
    println!(
        "  all ready after {:.0} ms, failures={failures}; identify to READY {}",
        milliseconds(everyone_ready_after),
        LatencySummary::from_unsorted(durations.clone())
    );
    println!(
        "  READY average {:.0} B",
        ready_bytes as f64 / durations.len().max(1) as f64
    );
    if let Some(report) = server_report {
        println!(
            "  {report} cpu/identify={:.0}us\n    per identify: {}",
            report.cpu_microseconds_per(durations.len() as u64),
            report.kernel_counters_per(durations.len() as u64)
        );
    }
    for mut socket in sockets {
        socket.close(None).await?;
    }
    Ok(())
}
