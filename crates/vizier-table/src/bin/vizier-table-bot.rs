#![forbid(unsafe_code)]
#![deny(clippy::wildcard_enum_match_arm)]

//! `vizier-table-bot`: a `magic-table/v1` guest bot on standard input and
//! output, or at a remote table over a WebSocket.

use std::error::Error;
use std::process::ExitCode;

use clap::{Parser, ValueEnum};
use magic_table_proto::{ClientToServerMessage, ObservationMode, SeatRole};
use magic_table_transport::{
    FrameLimits, StdioNdjsonTransport, WebSocketConfig, WebSocketTransport,
};
use vizier_table::bot::{BotMode, BotOptions, TableBot, TimeLimit};
use vizier_table::native::{load_default_pack, now_ms, run_bot, run_remote_bot};

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Mode {
    Mcts,
    Minimax,
    Heuristic,
}

impl From<Mode> for BotMode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Mcts => Self::Mcts,
            Mode::Minimax => Self::Minimax,
            Mode::Heuristic => Self::Heuristic,
        }
    }
}

#[derive(Debug, Parser)]
#[command(name = "vizier-table-bot", about = "Vizier magic-table/v1 guest bot")]
struct Cli {
    /// The name that the bot gives to the table.
    #[arg(long, default_value = "vizier-bot")]
    name: String,
    /// How the bot decides.
    #[arg(long, value_enum, default_value_t = Mode::Mcts)]
    mode: Mode,
    /// The most search nodes for a decision.
    #[arg(long, default_value_t = 250)]
    sims: u64,
    /// How many worlds a search looks at (1 to 8).
    #[arg(long, default_value_t = 2)]
    worlds: usize,
    /// The longest search for a decision, in milliseconds.
    #[arg(long, default_value_t = 250)]
    deadline_ms: u64,
    /// The greatest depth of a search.
    #[arg(long, default_value_t = 4)]
    max_depth: u16,
    /// Decides what the bot draws at random.
    #[arg(long, default_value_t = BotOptions::default().seed)]
    seed: u64,
    /// Play on standard input and output. This is the default.
    #[arg(long, conflicts_with = "connect")]
    stdio: bool,
    /// Play at a remote table with this WebSocket address.
    #[arg(long, requires = "table", requires = "token")]
    connect: Option<String>,
    /// The ID of the remote table.
    #[arg(long, alias = "table-id")]
    table: Option<String>,
    /// The token of the seat at the remote table.
    #[arg(long)]
    token: Option<String>,
}

fn run(cli: Cli) -> Result<(), Box<dyn Error>> {
    let options = BotOptions {
        name: cli.name,
        mode: cli.mode.into(),
        max_nodes: cli.sims,
        worlds: cli.worlds,
        max_depth: cli.max_depth,
        seed: cli.seed,
        time: Some(TimeLimit {
            now_ms,
            decision_ms: cli.deadline_ms,
        }),
    };
    let pack = match options.mode {
        BotMode::Mcts | BotMode::Minimax => Some(load_default_pack()?),
        BotMode::Heuristic => None,
    };
    let mut bot = TableBot::new(options, pack);
    let Some(url) = cli.connect else {
        let mut transport = StdioNdjsonTransport::from_process_stdio(FrameLimits::bot_to_server());
        return run_bot(&mut bot, &mut transport);
    };
    let join = ClientToServerMessage::JoinTable {
        table_id: cli.table.unwrap_or_default(),
        seat_token: cli.token.unwrap_or_default(),
        role: SeatRole::Player,
        preferred_observation_mode: ObservationMode::FullEveryDecision,
    };
    tokio::runtime::Runtime::new()?.block_on(async {
        let mut transport =
            WebSocketTransport::connect(&url, WebSocketConfig::bot_client()).await?;
        run_remote_bot(&mut bot, &mut transport, join).await
    })
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("vizier-table-bot: {error}");
            ExitCode::FAILURE
        }
    }
}
