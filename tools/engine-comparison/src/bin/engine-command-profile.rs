//! Attribute disposable engine time to submitted command kinds and positions.
//! Per-command clock reads make this diagnostic, not the raw-game benchmark.
#[expect(dead_code, reason = "This profiler does not generate Cantrip scripts.")]
#[path = "../scenario.rs"]
mod scenario;
#[path = "../thread_clock.rs"]
mod thread_clock;
#[path = "../vizier_driver.rs"]
mod vizier_driver;

use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;
use vizier_magic::{ExecutionMode, MagicOutcome};

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let games: usize = args.get(1).map(|s| s.parse().unwrap()).unwrap_or(100);
    let mut scenario = scenario::Scenario::load();
    scenario.deck_size = args.get(2).map(|s| s.parse().unwrap()).unwrap_or(60);
    assert!(games > 0);
    let transcript = vizier_driver::prepare(&scenario, ExecutionMode::Search);
    let mut totals = vec![0_u128; transcript.commands.len()];
    let mut cpu_totals = vec![Some(0_u128); transcript.commands.len()];
    let mut positions = Vec::new();
    for game in 0..=games {
        let mut engine = transcript.initial.clone();
        let commands = transcript.commands.clone();
        for (index, (meta, command)) in commands.into_iter().enumerate() {
            if game == 0 {
                let turn = &engine.state().active_flow_context().unwrap().flow().turn;
                positions.push(serde_json::json!({
                    "turn":turn.turn.0,"phase":format!("{:?}",turn.phase),"step":format!("{:?}",turn.step),
                }));
            }
            let cpu_started = thread_clock::nanoseconds();
            let started = Instant::now();
            let outcome = black_box(engine.submit(meta, command));
            engine.experimental_trim_search_history();
            let elapsed = started.elapsed().as_nanos();
            let cpu_elapsed = cpu_started
                .zip(thread_clock::nanoseconds())
                .and_then(|(start, end)| end.checked_sub(start));
            assert!(!matches!(
                outcome,
                MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_) | MagicOutcome::WorkYield(_)
            ));
            if game > 0 {
                totals[index] += elapsed;
                cpu_totals[index] = cpu_totals[index].zip(cpu_elapsed).map(|(a, b)| a + b);
            }
        }
        assert_eq!(engine.state(), transcript.final_engine.state());
    }
    let mut groups = BTreeMap::<String, (usize, u128, Option<u128>)>::new();
    let mut commands = Vec::new();
    for (index, ((_, command), elapsed)) in transcript.commands.iter().zip(&totals).enumerate() {
        let command = format!("{command:?}");
        let kind = command.split([' ', '{', '(']).next().unwrap().to_owned();
        let group = groups.entry(kind).or_insert((0, 0, Some(0)));
        group.0 += 1;
        group.1 += elapsed;
        group.2 = group.2.zip(cpu_totals[index]).map(|(a, b)| a + b);
        commands.push(serde_json::json!({"index":index,"command":command,"position":positions[index],"ns_per_game":elapsed / games as u128,"cpu_ns_per_game":cpu_totals[index].map(|n| n / games as u128)}));
    }
    let groups: Vec<_> = groups.into_iter().map(|(kind, (count, elapsed, cpu))| {
        serde_json::json!({"kind":kind,"submissions_per_game":count,"ns_per_game":elapsed / games as u128,"cpu_ns_per_game":cpu.map(|n| n / games as u128)})
    }).collect();
    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
        "note":"Diagnostic only: per-command clock reads add overhead. Outcome checks are untimed. Preparation, cloning and final state checks are outside command timers.",
        "scenario":scenario.name,"games":games,"deck_size":scenario.deck_size,"groups":groups,"commands":commands,
    })).unwrap());
}
