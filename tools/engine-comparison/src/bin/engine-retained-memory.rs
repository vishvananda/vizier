//! Track live requested heap bytes between repeated, verified native games.
//! This includes thread-local caches and excludes allocator overhead and RSS.
#[path = "../allocation.rs"]
mod allocation;
#[expect(dead_code, reason = "This diagnostic runs only the Vizier transcript.")]
#[path = "../scenario.rs"]
mod scenario;
#[path = "../vizier_driver.rs"]
mod vizier_driver;

use std::hint::black_box;

use serde::Serialize;
use vizier_magic::{ExecutionMode, MagicOutcome};

#[global_allocator]
static ALLOCATOR: allocation::Allocator = allocation::Allocator;

#[derive(Serialize)]
struct Sample {
    completed_games: usize,
    interval_games: usize,
    live_bytes: u64,
    interval_allocation_calls: u64,
    interval_requested_bytes: u64,
    interval_peak_live_bytes: u64,
}

fn game(transcript: &vizier_driver::Transcript, mode: ExecutionMode) {
    let mut engine = transcript.initial.clone();
    let commands = transcript.commands.clone();
    for (meta, command) in commands {
        let outcome = black_box(engine.submit(meta, command));
        assert!(!matches!(
            outcome,
            MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_) | MagicOutcome::WorkYield(_)
        ));
        drop(outcome);
        if mode == ExecutionMode::Search {
            engine.experimental_trim_search_history();
        }
    }
    assert_eq!(engine.state(), transcript.final_engine.state());
}

fn measure(
    transcript: &vizier_driver::Transcript,
    mode: ExecutionMode,
    games: usize,
    samples: &mut Vec<Sample>,
) {
    let mut previous = 0;
    let mut point = 1;
    while previous < games {
        let point_games = point.min(games);
        let initial_live = allocation::live_bytes();
        allocation::begin();
        for _ in previous..point_games {
            game(transcript, mode);
        }
        let (calls, requested, extra_peak) = allocation::end();
        samples.push(Sample {
            completed_games: point_games,
            interval_games: point_games - previous,
            live_bytes: allocation::live_bytes(),
            interval_allocation_calls: calls,
            interval_requested_bytes: requested,
            interval_peak_live_bytes: initial_live + extra_peak,
        });
        previous = point_games;
        point = point.saturating_mul(2);
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mode_name = args.get(1).map(String::as_str).unwrap_or("search");
    let mode = match mode_name {
        "search" => ExecutionMode::Search,
        "production" => ExecutionMode::Production,
        _ => panic!("expected search or production"),
    };
    let mut scenario = scenario::Scenario::load();
    scenario.deck_size = args.get(2).map(|s| s.parse().unwrap()).unwrap_or(60);
    let games = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(256);
    assert!(games > 0);
    assert!(std::env::var_os("CANTRIP_VERIFY").is_none());
    // Allocate reporting storage before the first live-byte baseline. Recording
    // a sample must not grow the heap that subsequent samples measure.
    let mut samples = Vec::with_capacity(usize::BITS as usize + 1);
    let transcript = vizier_driver::prepare(&scenario, mode);
    let after_preparation_live_bytes = allocation::live_bytes();
    measure(&transcript, mode, games, &mut samples);
    drop(transcript);
    let after_drop_transcript_live_bytes = allocation::live_bytes();
    let deck_size = scenario.deck_size;
    drop(scenario);
    let after_drop_scenario_live_bytes = allocation::live_bytes();
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "scope": "Live requested bytes on the benchmark thread, including retained caches. Each game includes engine/script cloning, ordinary command execution and final state verification. Game-owned values are dropped before sampling. The transcript and fixed-capacity sample buffer remain live until stated otherwise. No RSS, allocator-overhead or CPU-time claim.",
            "mode": mode_name,
            "deck_size": deck_size,
            "games": games,
            "after_preparation_live_bytes": after_preparation_live_bytes,
            "samples": samples,
            "after_drop_transcript_live_bytes": after_drop_transcript_live_bytes,
            "after_drop_scenario_live_bytes": after_drop_scenario_live_bytes,
        }))
        .unwrap()
    );
}
