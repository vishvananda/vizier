#[cfg(feature = "allocations")]
mod allocation;
mod cantrip_driver;
mod measure;
mod perf_control;
mod scenario;
mod trace;
mod traversal;
mod vizier_driver;
#[cfg(feature = "allocations")]
#[global_allocator]
static ALLOCATOR: allocation::Allocator = allocation::Allocator;

use measure::{Sample, measure};
use std::hint::black_box;
use vizier_magic::{ExecutionMode, MagicEngine, MagicOutcome};

fn raw_vizier(
    t: &vizier_driver::Transcript,
    mode: ExecutionMode,
    round: usize,
    games: usize,
    group_width: Option<usize>,
) -> Sample {
    let mut engines: Vec<_> = (0..games).map(|_| t.initial.clone()).collect();
    let mut scripts: Vec<_> = (0..games).map(|_| t.commands.clone().into_iter()).collect();
    let label = if mode == ExecutionMode::Search {
        "raw_game_search"
    } else {
        "raw_game_production"
    };
    let counters = perf_control::start(label, round);
    let sample = measure("vizier", label, round, games, || {
        if let Some(width) = group_width {
            for (group, lines) in engines.chunks_mut(width).zip(scripts.chunks_mut(width)) {
                MagicEngine::run_search_group(
                    group,
                    |index, _| lines[index].next(),
                    |_, outcome| {
                        black_box(outcome);
                    },
                )
                .unwrap();
                assert!(lines.iter().all(|line| line.len() == 0));
            }
            return;
        }
        for (engine, commands) in engines.iter_mut().zip(scripts) {
            for (meta, command) in commands {
                black_box(engine.submit(meta, command));
                if mode == ExecutionMode::Search {
                    engine.experimental_trim_search_history();
                }
            }
        }
    });
    perf_control::stop(counters);
    for engine in &engines {
        assert_eq!(engine.state(), t.final_engine.state());
    }
    sample
}

fn raw_cantrip(
    t: &cantrip_driver::Transcript,
    round: usize,
    games: usize,
    group_width: Option<usize>,
) -> Sample {
    let mut engines: Vec<_> = (0..games).map(|_| t.initial.fork_for_search()).collect();
    let mut scripts: Vec<_> = (0..games).map(|_| t.commands.clone().into_iter()).collect();
    let counters = perf_control::start("raw_game", round);
    let sample = measure("cantrip", "raw_game", round, games, || {
        if let Some(width) = group_width {
            for (group, lines) in engines.chunks_mut(width).zip(scripts.chunks_mut(width)) {
                for _ in 0..t.commands.len() {
                    for (engine, line) in group.iter_mut().zip(lines.iter_mut()) {
                        let (request, player, answer) = line.next().unwrap();
                        engine.answer(request, player, answer).unwrap();
                    }
                }
            }
            return;
        }
        for (engine, commands) in engines.iter_mut().zip(scripts) {
            for (request, player, answer) in commands {
                engine.answer(request, player, answer).unwrap();
            }
        }
    });
    perf_control::stop(counters);
    for engine in &engines {
        assert_eq!(engine.state, t.final_game.state);
    }
    sample
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let arg = |name: &str, default: usize| {
        args.iter()
            .position(|a| a == name)
            .map(|i| args[i + 1].parse().unwrap())
            .unwrap_or(default)
    };
    let games = arg("--games", 20);
    let rounds = arg("--rounds", 7);
    let repeats = arg("--branches", 5);
    let search_only = args.iter().any(|arg| arg == "--search-only");
    let group_width = args
        .iter()
        .any(|a| a == "--group-width")
        .then(|| arg("--group-width", 0));
    assert!(
        group_width.is_none_or(|width| search_only && width > 0),
        "a positive --group-width requires --search-only"
    );
    assert!(games > 0 && rounds > 0 && repeats > 0);
    assert!(
        std::env::var_os("CANTRIP_VERIFY").is_none(),
        "verification is outside timing"
    );
    let mut scenario = scenario::Scenario::load();
    if cfg!(feature = "supported-pack") {
        scenario.name.push_str("-supported");
    }
    scenario.deck_size = arg("--deck-size", scenario.deck_size);
    eprintln!("Preparing and verifying {}", scenario.name);
    let production = vizier_driver::prepare(&scenario, ExecutionMode::Production);
    let search = vizier_driver::prepare(&scenario, ExecutionMode::Search);
    let cantrip = cantrip_driver::prepare(&scenario);
    let priority_boundaries = trace::verify(&search, &cantrip);
    let roots = traversal::vizier_roots(&search);
    let c_roots = traversal::cantrip_roots(&cantrip);
    eprintln!(
        "Verified full game: Vizier {} submissions, Cantrip {} answers; {} / {} branch roots",
        search.commands.len(),
        cantrip.commands.len(),
        roots.len(),
        c_roots.len()
    );
    let mut samples = Vec::new();
    for round in 0..=rounds {
        // Warmup round is discarded. Reverse engine order in alternate rounds.
        let order = if round.is_multiple_of(2) {
            [0, 1, 2]
        } else {
            [2, 1, 0]
        };
        for which in order {
            if search_only && which == 0 {
                continue;
            }
            let sample = match which {
                0 => raw_vizier(&production, ExecutionMode::Production, round, games, None),
                1 => raw_cantrip(&cantrip, round, games, group_width),
                _ => raw_vizier(&search, ExecutionMode::Search, round, games, group_width),
            };
            if round > 0 {
                samples.push(sample);
            }
        }
        if !search_only {
            let mut branch = traversal::run_vizier(&roots, round, repeats);
            branch.extend(traversal::run_cantrip(&c_roots, round, repeats));
            if round > 0 {
                samples.extend(branch);
            }
        }
        eprintln!("Round {round}/{rounds} complete");
    }
    let mut report = serde_json::json!({
        "scenario": scenario.name, "deck_size": scenario.deck_size,
        "allocation_build": cfg!(feature="allocations"),
        "instruction_count_build": cfg!(feature="instruction-counts"),
        "instruction_count_scope": "Process-wide macOS proc_pid_rusage V4 retired instructions and cycles around the measured closure; includes charged kernel work and counter/clock overhead. Preparation, initial clones and final-state checks are excluded for raw games. Unsupported or non-increasing counters are null. Instruction counts are work evidence; cycles and elapsed times remain sensitive to contention and throttling.",
        "vizier_submissions": search.commands.len(), "cantrip_answers": cantrip.commands.len(),
        "matched_priority_boundaries": priority_boundaries,
        "expected_life": scenario.expected_life, "samples": samples,
    });
    if let Some(width) = group_width {
        report["group_width"] = width.into();
    }
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

pub fn accepted(outcome: &MagicOutcome) {
    assert!(
        !matches!(
            outcome,
            MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_) | MagicOutcome::WorkYield(_)
        ),
        "{outcome:?}"
    );
}
