//! `mellow-bench`: seeds an isolated instance and measures `mellow-server` and the bytes a client
//! exchanges with it (docs/performance/2026-12/server.md, tools/mellow-bench/README.md).
//!
//! Never point it at a production instance: `seed` creates hundreds of accounts and tens of
//! thousands of messages.

// A measuring command-line tool: its results are its standard output.
#![allow(clippy::print_stdout)]
// Counts and durations here stay far below 2^52, where these casts lose nothing that matters.
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

mod fanout;
mod gateway_client;
mod http_bench;
mod instance;
mod network_bytes;
mod ready;
mod seed;
mod server_process;
mod statistics;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(about = "Seeds and measures an isolated mellow-server instance")]
struct CommandLine {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Creates accounts, guilds and messages on a fresh instance and writes the state file.
    Seed(seed::SeedArguments),
    /// Closed-loop load on one REST route: throughput, latency, bytes, server CPU.
    Bench(http_bench::BenchArguments),
    /// Gateway clients online while messages are sent at a fixed rate: delivery latency.
    Fanout(fanout::FanoutArguments),
    /// Identify to `READY`: time and size, one user or a storm.
    Ready(ready::ReadyArguments),
    /// Bytes a client exchanges: start, events by type, reconnection.
    Bytes(network_bytes::BytesArguments),
}

fn main() -> Result<()> {
    let command_line = CommandLine::parse();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async move {
        match command_line.command {
            Command::Seed(arguments) => seed::run(arguments).await,
            Command::Bench(arguments) => http_bench::run(arguments).await,
            Command::Fanout(arguments) => fanout::run(arguments).await,
            Command::Ready(arguments) => ready::run(arguments).await,
            Command::Bytes(arguments) => network_bytes::run(arguments).await,
        }
    })
}
