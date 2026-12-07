//! Diagnose large allocation call sites for one raw game; never timing evidence.
#[path = "../allocation_trace.rs"]
mod allocation_trace;
#[path = "../cantrip_driver.rs"]
mod cantrip_driver;
#[path = "../scenario.rs"]
mod scenario;
#[path = "../vizier_driver.rs"]
mod vizier_driver;

#[global_allocator]
static ALLOCATOR: allocation_trace::Tracer = allocation_trace::Tracer;

use std::hint::black_box;
use vizier_magic::ExecutionMode;

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("search");
    let mut scenario = scenario::Scenario::load();
    scenario.deck_size = args.get(2).map(|s| s.parse().unwrap()).unwrap_or(240);
    let minimum = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(4096);
    assert!(std::env::var_os("CANTRIP_VERIFY").is_none());
    match mode {
        "search" | "production" => {
            let execution = if mode == "search" {
                ExecutionMode::Search
            } else {
                ExecutionMode::Production
            };
            let transcript = vizier_driver::prepare(&scenario, execution);
            let mut engine = transcript.initial.clone();
            let commands = transcript.commands.clone();
            allocation_trace::start(minimum);
            for (meta, command) in commands {
                black_box(engine.submit(meta, command));
                if execution == ExecutionMode::Search {
                    engine.experimental_trim_search_history();
                }
            }
            allocation_trace::stop();
            assert_eq!(engine.state(), transcript.final_engine.state());
        }
        "cantrip" => {
            let transcript = cantrip_driver::prepare(&scenario);
            let mut engine = transcript.initial.fork_for_search();
            let commands = transcript.commands.clone();
            allocation_trace::start(minimum);
            for command in commands {
                cantrip_driver::submit(&mut engine, &command);
            }
            allocation_trace::stop();
            assert_eq!(engine.state, transcript.final_game.state);
        }
        _ => panic!("expected production, search, or cantrip"),
    }
    println!("Verified {mode} game; allocation stacks are on stderr");
}
