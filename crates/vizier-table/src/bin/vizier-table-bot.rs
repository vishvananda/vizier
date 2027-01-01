#![forbid(unsafe_code)]
#![deny(clippy::wildcard_enum_match_arm)]

//! `vizier-table-bot`: `magic-table/v1` Guest Bot binary for Vizier supporting
//! local stdio NDJSON (`--stdio`) and remote WebSocket (`--connect ws://...`).

use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use magic_table_botkit::{BotClient, RemoteJoinConfig};
use magic_table_proto::{ObservationMode, SeatRole};
use vizier_table::bot::{VizierBot, VizierBotConfig};
use vizier_table::shadow::{VizierBotMode, VizierSearchOptions};

#[derive(Clone, Copy, Debug, ValueEnum)]
enum CliMode {
    Mcts,
    Minimax,
    Heuristic,
}

impl From<CliMode> for VizierBotMode {
    fn from(value: CliMode) -> Self {
        match value {
            CliMode::Mcts => Self::Mcts,
            CliMode::Minimax => Self::Minimax,
            CliMode::Heuristic => Self::Heuristic,
        }
    }
}

#[derive(Debug, Parser)]
#[command(name = "vizier-table-bot", about = "Vizier magic-table/v1 guest bot")]
struct Cli {
    /// Display name announced during `hello`.
    #[arg(long, default_value = "vizier-bot")]
    name: String,
    /// Decision mode (`mcts` default, `minimax`, or `heuristic` fallback).
    #[arg(long, value_enum, default_value_t = CliMode::Mcts)]
    mode: CliMode,
    /// Maximum search nodes per decision (`SearchLimits::max_nodes`).
    #[arg(long, default_value_t = 250)]
    sims: u64,
    /// Number of posterior-sampled hidden-information worlds (`1..=8`).
    #[arg(long, default_value_t = 2)]
    worlds: usize,
    /// Per-decision search deadline in milliseconds.
    #[arg(long, default_value_t = 250)]
    deadline_ms: u64,
    /// Maximum search depth.
    #[arg(long, default_value_t = 4)]
    max_depth: u16,
    /// Deterministic RNG seed for posterior sampling.
    #[arg(long, default_value_t = 0x5649_5a49_4552_0001)]
    seed: u64,
    /// Run over local stdio NDJSON pipes (default when `--connect` is omitted).
    #[arg(long, default_value_t = false)]
    stdio: bool,
    /// Connect to a remote `table-server` WebSocket endpoint.
    #[arg(long)]
    connect: Option<String>,
    /// Remote table identifier (required with `--connect`).
    #[arg(long, alias = "table-id")]
    table: Option<String>,
    /// Seat authentication token (required with `--connect`).
    #[arg(long)]
    token: Option<String>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let cfg = VizierBotConfig {
        name: cli.name,
        search: VizierSearchOptions {
            mode: cli.mode.into(),
            sims: cli.sims,
            worlds: cli.worlds,
            deadline_ms: cli.deadline_ms,
            max_depth: cli.max_depth,
            seed: cli.seed,
        },
    };
    let mut client = BotClient::new(VizierBot::with_config(cfg));

    if let Some(url) = cli.connect {
        let Some(table_id) = cli.table else {
            eprintln!("vizier-table-bot error: --table is required with --connect");
            return ExitCode::FAILURE;
        };
        let Some(seat_token) = cli.token else {
            eprintln!("vizier-table-bot error: --token is required with --connect");
            return ExitCode::FAILURE;
        };
        let rt = match tokio::runtime::Runtime::new() {
            Ok(rt) => rt,
            Err(err) => {
                eprintln!("vizier-table-bot runtime error: {err}");
                return ExitCode::FAILURE;
            }
        };
        let join = RemoteJoinConfig {
            table_id,
            seat_token,
            role: SeatRole::Player,
            preferred_observation_mode: ObservationMode::FullEveryDecision,
        };
        match rt.block_on(client.connect_and_run(&url, join)) {
            Ok(_) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("vizier-table-bot ws error: {err}");
                ExitCode::FAILURE
            }
        }
    } else {
        match client.run_stdio() {
            Ok(_) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("vizier-table-bot stdio error: {err}");
                ExitCode::FAILURE
            }
        }
    }
}
