//! Long-running raw-engine loop for an external sampling profiler.
//! Initial cloning and final disposal are visible as separate stack frames;
//! this loop is for attribution, not a replacement for the timing benchmark.
#[path = "../cantrip_driver.rs"]
mod cantrip_driver;
#[path = "../scenario.rs"]
mod scenario;
#[path = "../vizier_driver.rs"]
mod vizier_driver;

use std::hint::black_box;
use std::io::Write;
use std::time::{Duration, Instant};
use vizier_magic::ExecutionMode;

#[inline(never)]
fn vizier_game(t: &vizier_driver::Transcript, search: bool) {
    let mut engine = t.initial.clone();
    let commands = t.commands.clone();
    for (meta, command) in commands {
        black_box(engine.submit(meta, command));
        if search {
            engine.experimental_trim_search_history();
        }
    }
    black_box(engine);
}

#[inline(never)]
fn cantrip_game(t: &cantrip_driver::Transcript) {
    let mut engine = t.initial.fork_for_search();
    for command in &t.commands {
        cantrip_driver::submit(&mut engine, command);
    }
    black_box(engine);
}

fn run(mode: &str, seconds: u64, mut game: impl FnMut()) {
    game();
    println!("READY {} {mode}", std::process::id());
    std::io::stdout().flush().unwrap();
    let started = Instant::now();
    let mut games = 0;
    while started.elapsed() < Duration::from_secs(seconds) {
        game();
        games += 1;
    }
    println!(
        "DONE {games} games in {:.3} seconds",
        started.elapsed().as_secs_f64()
    );
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("production");
    let seconds = args.get(2).map(|s| s.parse().unwrap()).unwrap_or(15);
    let mut scenario = scenario::Scenario::load();
    scenario.deck_size = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(60);
    assert!(std::env::var_os("CANTRIP_VERIFY").is_none());
    match mode {
        "production" | "search" => {
            let execution = if mode == "search" {
                ExecutionMode::Search
            } else {
                ExecutionMode::Production
            };
            let t = vizier_driver::prepare(&scenario, execution);
            // Preparation checked the expected terminal state.
            black_box(&t.final_engine);
            run(mode, seconds, || {
                vizier_game(&t, execution == ExecutionMode::Search)
            });
        }
        "cantrip" => {
            let t = cantrip_driver::prepare(&scenario);
            black_box(&t.final_game);
            run(mode, seconds, || cantrip_game(&t));
        }
        _ => panic!("expected production, search, or cantrip"),
    }
}
