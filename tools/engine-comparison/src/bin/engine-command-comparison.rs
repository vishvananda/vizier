//! Per-command attribution for both engines; instrumentation is not throughput evidence.
#[cfg(feature = "allocations")]
#[path = "../allocation.rs"]
mod allocation;
#[path = "../cantrip_driver.rs"]
mod cantrip_driver;
#[path = "../scenario.rs"]
mod scenario;
#[path = "../thread_clock.rs"]
mod thread_clock;
#[path = "../vizier_driver.rs"]
mod vizier_driver;

#[cfg(feature = "allocations")]
#[global_allocator]
static ALLOCATOR: allocation::Allocator = allocation::Allocator;

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Instant;
use vizier_magic::ExecutionMode;

#[derive(Clone, Default)]
struct Totals {
    calls: u64,
    wall_ns: u128,
    cpu_ns: Option<u128>,
    allocations: u64,
    allocated_bytes: u64,
}

impl Totals {
    fn add(&mut self, sample: &Self) {
        self.cpu_ns = if self.calls == 0 {
            sample.cpu_ns
        } else {
            self.cpu_ns.zip(sample.cpu_ns).map(|(a, b)| a + b)
        };
        self.calls += sample.calls;
        self.wall_ns += sample.wall_ns;
        self.allocations += sample.allocations;
        self.allocated_bytes += sample.allocated_bytes;
    }

    fn per_game(&self, games: usize) -> Value {
        json!({
            "commands": self.calls / games as u64,
            "wall_ns": self.wall_ns / games as u128,
            "cpu_ns": self.cpu_ns.map(|n| n / games as u128),
            "allocations": cfg!(feature = "allocations").then_some(self.allocations / games as u64),
            "allocated_bytes": cfg!(feature = "allocations").then_some(self.allocated_bytes / games as u64),
        })
    }
}

fn measured(run: impl FnOnce()) -> Totals {
    #[cfg(feature = "allocations")]
    allocation::begin();
    let cpu_start = thread_clock::nanoseconds();
    let start = Instant::now();
    run();
    let wall_ns = start.elapsed().as_nanos();
    let cpu_ns = cpu_start
        .zip(thread_clock::nanoseconds())
        .and_then(|(a, b)| b.checked_sub(a));
    #[cfg(feature = "allocations")]
    let (allocations, allocated_bytes, _) = allocation::end();
    #[cfg(not(feature = "allocations"))]
    let (allocations, allocated_bytes) = (0, 0);
    Totals {
        calls: 1,
        wall_ns,
        cpu_ns,
        allocations,
        allocated_bytes,
    }
}

fn kind(value: &str) -> &str {
    value.split([' ', '{', '(']).next().unwrap()
}

fn report(
    scenario: &scenario::Scenario,
    mode: &str,
    games: usize,
    descriptions: Vec<String>,
    labels: Vec<String>,
    positions: Vec<Value>,
    totals: Vec<Totals>,
) {
    let mut groups = BTreeMap::<String, Totals>::new();
    let mut all = Totals::default();
    let mut commands = Vec::new();
    for (index, sample) in totals.iter().enumerate() {
        groups.entry(labels[index].clone()).or_default().add(sample);
        all.add(sample);
        commands.push(json!({"index": index, "command": descriptions[index],
            "position": positions[index], "per_game": sample.per_game(games)}));
    }
    let groups: BTreeMap<_, _> = groups
        .into_iter()
        .map(|(name, value)| (name, value.per_game(games)))
        .collect();
    println!("{}", serde_json::to_string_pretty(&json!({
        "note": "Diagnostic per-command clocks add overhead. One warmup game is discarded. Preparation, command descriptions, input clones and final assertions are outside measurement. Submission/answer, returned-outcome disposal and Search history trimming are measured. Allocation builds must not be used for timing conclusions. Native command groups are not equivalent semantic units across engines.",
        "mode": mode, "scenario": scenario.name, "deck_size": scenario.deck_size,
        "games": games, "allocation_build": cfg!(feature = "allocations"),
        "total_per_game": all.per_game(games), "groups_per_game": groups, "commands": commands,
    })).unwrap());
}

fn vizier(scenario: &scenario::Scenario, games: usize) {
    let t = vizier_driver::prepare(scenario, ExecutionMode::Search);
    let descriptions: Vec<_> = t.commands.iter().map(|(_, c)| format!("{c:?}")).collect();
    let labels = descriptions.iter().map(|c| kind(c).to_owned()).collect();
    let mut totals = vec![Totals::default(); t.commands.len()];
    let mut positions = Vec::new();
    for game in 0..=games {
        let mut engine = t.initial.clone();
        let commands = t.commands.clone();
        for (index, (meta, command)) in commands.into_iter().enumerate() {
            if game == 0 {
                let turn = &engine.state().active_flow_context().unwrap().flow().turn;
                positions.push(json!({"turn": turn.turn.0,
                    "phase": format!("{:?}", turn.phase), "step": format!("{:?}", turn.step),
                    "event_cursor_before": engine.state().next_event().0}));
            }
            let sample = measured(|| {
                black_box(engine.submit(meta, command));
                engine.experimental_trim_search_history();
            });
            if game == 0 {
                positions[index]["event_cursor_after"] = json!(engine.state().next_event().0);
            }
            if game > 0 {
                totals[index].add(&sample);
            }
        }
        assert_eq!(engine.state(), t.final_engine.state());
    }
    report(
        scenario,
        "search",
        games,
        descriptions,
        labels,
        positions,
        totals,
    );
}

fn cantrip(scenario: &scenario::Scenario, games: usize) {
    let t = cantrip_driver::prepare(scenario);
    let descriptions: Vec<_> = t
        .commands
        .iter()
        .map(|(_, _, c)| format!("{c:?}"))
        .collect();
    let labels = t
        .commands
        .iter()
        .zip(&descriptions)
        .map(|((_, _, c), text)| {
            if let cantrip_engine::Answer::Act(action) = c {
                format!("Act({:?})", action.kind)
            } else {
                kind(text).to_owned()
            }
        })
        .collect();
    let mut totals = vec![Totals::default(); t.commands.len()];
    let mut positions = Vec::new();
    for game in 0..=games {
        let mut engine = t.initial.fork_for_search();
        let commands = t.commands.clone();
        for (index, (request, player, answer)) in commands.into_iter().enumerate() {
            if game == 0 {
                positions.push(json!({"turn": engine.state.turn.number,
                    "step_raw": engine.state.turn.step_raw,
                    "event_log_before": engine.log.len()}));
            }
            let sample = measured(|| {
                engine.answer(request, player, answer).unwrap();
            });
            if game == 0 {
                positions[index]["event_log_after"] = json!(engine.log.len());
            }
            if game > 0 {
                totals[index].add(&sample);
            }
        }
        assert_eq!(engine.state, t.final_game.state);
    }
    report(
        scenario,
        "cantrip",
        games,
        descriptions,
        labels,
        positions,
        totals,
    );
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("search");
    let games = args.get(2).map_or(100, |s| s.parse().unwrap());
    let mut scenario = scenario::Scenario::load();
    scenario.deck_size = args.get(3).map_or(60, |s| s.parse().unwrap());
    assert!(games > 0 && std::env::var_os("CANTRIP_VERIFY").is_none());
    match mode {
        "search" => vizier(&scenario, games),
        "cantrip" => cantrip(&scenario, games),
        _ => panic!("expected search or cantrip"),
    }
}
