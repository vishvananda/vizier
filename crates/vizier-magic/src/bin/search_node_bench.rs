//! What one search node costs on a puzzle board: the fork, one transition,
//! the rules key, the decision enumeration and the evaluation, then a bounded
//! decision search for nodes per second. A run takes seconds; it is the loop
//! for making state visits cheap.
//!
//! Run `cargo run --release -p vizier-magic --features compiler --bin search_node_bench --
//! [t21|t23|t25|t26|wide|lord] [nodes] [mode]`.
#![allow(
    clippy::cast_precision_loss,
    reason = "a diagnostic that prints counts as rates"
)]

use std::hint::black_box;
use std::time::{Duration, Instant};

#[cfg(feature = "allocation-profiling")]
#[global_allocator]
static ALLOCATOR: vizier_magic::performance::allocation::TrackingAllocator =
    vizier_magic::performance::allocation::TrackingAllocator::new();

use vizier_core::PlayerId;
use vizier_magic::bench_boards;
use vizier_magic::bot_search::{
    DecisionPosition, MaterialEvaluator, ObjectivePosition, ProofLimits, SearchLimits,
    SearchPosition, SearchTransition, TurnObjective, belief_minimax, prove,
};
use vizier_magic::{
    CardPack, HypotheticalPosition, MAX_SIMULATION_ACTIONS, PuzzleSetup, SimulationAction,
    SimulationActionKind, SimulationTransition,
};

fn time(iterations: u32, mut run: impl FnMut()) -> Duration {
    run();
    let started = Instant::now();
    for _ in 0..iterations {
        run();
    }
    started.elapsed() / iterations
}

/// Follows one script of edge substrings from the root, as `walk` does.
fn follow(root: &HypotheticalPosition, script: &str) -> Option<HypotheticalPosition> {
    let mut position = DecisionPosition::new(root.clone());
    for wanted in script.split(';').filter(|wanted| !wanted.is_empty()) {
        let edges = position
            .legal_actions(MAX_SIMULATION_ACTIONS)
            .expect("edges");
        let chosen = edges
            .actions
            .iter()
            .find(|decision| describe(decision).contains(wanted))?;
        let SearchTransition::Complete { position: next, .. } =
            position.fork_after(chosen, 4_096).expect("edge")
        else {
            return None;
        };
        position = next;
    }
    Some(position.position().clone())
}

/// Where the keys of two scripted lines, `VIZIER_WALK_A` and `VIZIER_WALK_B`,
/// disagree: the first differing trace lines with their context.
fn key_diff(root: &HypotheticalPosition) {
    let a = follow(root, &std::env::var("VIZIER_WALK_A").unwrap_or_default()).expect("line A");
    let b = follow(root, &std::env::var("VIZIER_WALK_B").unwrap_or_default()).expect("line B");
    println!(
        "keys {} | canonical {}",
        if a.transposition_key() == b.transposition_key() {
            "equal"
        } else {
            "differ"
        },
        if a.observe(PlayerId(1)).revision == b.observe(PlayerId(1)).revision {
            "same revision"
        } else {
            "different revision"
        },
    );
    let trace = a.rules_key_trace();
    let other = b.rules_key_trace();
    let mut printed = 0;
    for (index, (line, other_line)) in trace.iter().zip(other.iter()).enumerate() {
        if line != other_line {
            let section = trace[..index]
                .iter()
                .rposition(|line| line.starts_with('#'))
                .map_or("", |at| trace[at].as_str());
            let context = trace[index.saturating_sub(6)..index].join(" | ");
            println!("[{index}] in {section} after {context}\n    A {line}\n    B {other_line}");
            printed += 1;
            if printed >= 12 {
                break;
            }
        }
    }
    println!("trace lengths {} vs {}", trace.len(), other.len());
}

/// How much the key merges: positions reached and distinct keys among
/// them, per depth, breadth first from the root.
fn key_count(root: &HypotheticalPosition) {
    let depth: usize = std::env::var("VIZIER_KEY_DEPTH")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(4);
    let mut frontier = vec![root.clone()];
    let mut seen = std::collections::HashSet::new();
    seen.insert(root.transposition_key());
    for level in 1..=depth {
        let started = Instant::now();
        let mut next = Vec::new();
        let mut keys = std::collections::HashSet::new();
        let mut new_keys = 0;
        for position in &frontier {
            if position.terminal().is_some() {
                continue;
            }
            for edge in position.decisions(1024, 4_096).expect("edges").edges {
                let Some((reached, _)) = edge.reached(position, 4_096).expect("edge") else {
                    continue;
                };
                let key = reached.transposition_key();
                keys.insert(key);
                if seen.insert(key) {
                    new_keys += 1;
                    next.push(reached);
                }
            }
        }
        println!(
            "depth {level}: {} positions, {} distinct keys, {new_keys} unseen, {:.1}s",
            frontier
                .iter()
                .filter(|position| position.terminal().is_none())
                .count(),
            keys.len(),
            started.elapsed().as_secs_f64()
        );
        frontier = next;
    }
}

/// Plays a line by hand: `VIZIER_WALK` holds one substring per decision,
/// separated by `;`, and at each position the first edge whose description
/// contains the next substring is taken, after every edge there is listed.
/// An empty substring lists the edges and stops.
fn walk(root: &HypotheticalPosition, pack: &CardPack) {
    let script = std::env::var("VIZIER_WALK").unwrap_or_default();
    let board = |position: &HypotheticalPosition| {
        let view = position.observe(PlayerId(1));
        let permanents = view
            .battlefield
            .iter()
            .map(|card| {
                let name = match card.definition {
                    vizier_magic::VisiblePermanentDefinition::Card(definition) => {
                        pack.name_for_definition(definition).unwrap_or("?")
                    }
                    vizier_magic::VisiblePermanentDefinition::Token(_) => "token",
                    vizier_magic::VisiblePermanentDefinition::FaceDown => "face down",
                };
                format!(
                    "h{} {name} p{}{} {}/{}",
                    card.handle,
                    card.controller.0,
                    if card.tapped { " T" } else { "" },
                    card.power.map_or("-".to_owned(), |value| value.to_string()),
                    card.toughness
                        .map_or("-".to_owned(), |value| value.to_string()),
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "{:?}/{:?} stack {} | {permanents}",
            view.turn.phase, view.turn.step, view.priority.stack_size
        )
    };
    let objective = TurnObjective {
        player: PlayerId(1),
        last_turn: root.turn_ordinal(),
    };
    let mut position = ObjectivePosition::new(DecisionPosition::new(root.clone()), Some(objective));
    for wanted in script.split(';') {
        println!(
            "actor {:?} progress {} terminal {:?} {}",
            position.actor(),
            position.position().position().progress(PlayerId(1)),
            position.terminal_score(PlayerId(1)),
            board(position.position().position()),
        );
        if position.terminal_score(PlayerId(1)).is_some() {
            return;
        }
        if wanted == "ASSUME" {
            // Assume colorless mana without bound, as a detected loop would.
            match position.assume_unbounded_resources(PlayerId(1), &[5], &[]) {
                Some(assumed) => {
                    println!("assumed unbounded colorless mana");
                    position = assumed;
                }
                None => println!("already assumed"),
            }
            continue;
        }
        if wanted == "PROVE" {
            let limits = ProofLimits {
                max_nodes: 50_000,
                actions_per_node: MAX_SIMULATION_ACTIONS,
                ..ProofLimits::default()
            };
            let started = Instant::now();
            let report = prove(&position, PlayerId(1), limits).expect("proof search");
            println!(
                "proof {:?} nodes={} hits={} loops={} assumed={} line={} seconds={:.2}",
                report.value,
                report.stats.nodes,
                report.stats.cache_hits,
                report.stats.cycle_exclusions,
                report.stats.planning_steps,
                report.line.len(),
                started.elapsed().as_secs_f64(),
            );
            for decision in &report.line {
                println!("  {}", describe(decision));
            }
            continue;
        }
        let edges = position
            .legal_actions(MAX_SIMULATION_ACTIONS)
            .expect("edges");
        println!("arrival {:?}", position.arrival());
        for decision in &edges.actions {
            println!(
                "  {} [step {:?}]",
                describe(decision),
                position.loop_step_of(decision)
            );
        }
        let Some(chosen) = edges
            .actions
            .iter()
            .find(|decision| !wanted.is_empty() && describe(decision).contains(wanted))
        else {
            println!("no edge matches {wanted:?}");
            return;
        };
        println!("take: {}", describe(chosen));
        let SearchTransition::Complete { position: next, .. } =
            position.fork_after(chosen, 4_096).expect("edge")
        else {
            println!("work limit");
            return;
        };
        position = next;
    }
    println!(
        "end: actor {:?} terminal {:?}",
        position.actor(),
        position.terminal_score(PlayerId(1))
    );
}

/// Whether the key merges the orders of independent decisions: every pair
/// of two-decision lines with the same decision shapes that reach different
/// keys is printed with the first lines their keys disagree on.
fn key_orders(root: &HypotheticalPosition) {
    let shape = |decision: &vizier_magic::SimulationDecision| {
        decision
            .steps
            .iter()
            .map(|step| format!("{:?}", step.kind))
            .collect::<Vec<_>>()
            .join("/")
    };
    let depth: usize = std::env::var("VIZIER_KEY_DEPTH")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3);
    let mut reached: Vec<(Vec<String>, HypotheticalPosition)> = Vec::new();
    let mut frontier = vec![(Vec::new(), root.clone())];
    for _ in 0..depth {
        let mut next = Vec::new();
        for (path, position) in &frontier {
            if position.terminal().is_some() {
                continue;
            }
            for edge in position.decisions(1024, 4_096).expect("edges").edges {
                let Some((reached, _)) = edge.reached(position, 4_096).expect("edge") else {
                    continue;
                };
                let mut path = path.clone();
                path.push(shape(&edge.decision));
                next.push((path, reached));
            }
        }
        frontier = next;
    }
    reached.extend(frontier);
    // Only settled positions compare: an empty stack in the same step, so
    // the orders differ in nothing the rules could still tell apart.
    let settled: Vec<_> = reached
        .iter()
        .filter_map(|(path, position)| {
            let view = position.observe(PlayerId(1));
            (view.priority.stack_size == 0 && position.terminal().is_none()).then(|| {
                (
                    path,
                    position,
                    format!("{:?}/{:?}", view.turn.phase, view.turn.step),
                )
            })
        })
        .collect();
    let mut shown = 0;
    let mut merged = 0;
    for (index, (path, position, step)) in settled.iter().enumerate() {
        for (other_path, other, other_step) in &settled[index + 1..] {
            let mut sorted = (*path).clone();
            sorted.sort();
            let mut other_sorted = (*other_path).clone();
            other_sorted.sort();
            if sorted != other_sorted || path == other_path || step != other_step {
                continue;
            }
            if position.transposition_key() == other.transposition_key() {
                merged += 1;
                continue;
            }
            shown += 1;
            if shown > 6 {
                continue;
            }
            println!("differ: {path:?} vs {other_path:?}");
            let trace = position.rules_key_trace();
            let other_trace = other.rules_key_trace();
            let mut printed = 0;
            for (index, (line, other_line)) in trace.iter().zip(other_trace.iter()).enumerate() {
                if line != other_line {
                    let context = trace[index.saturating_sub(3)..index].join(" | ");
                    println!("  [{index}] after {context}\n    {line}\n    {other_line}");
                    printed += 1;
                    if printed >= 6 {
                        break;
                    }
                }
            }
            if trace.len() != other_trace.len() {
                println!("  trace lengths {} vs {}", trace.len(), other_trace.len());
            }
        }
    }
    println!(
        "{} positions at depth {depth}, {} settled; {merged} order pairs merged, {shown} differ",
        reached.len(),
        settled.len()
    );
}

fn describe(decision: &vizier_magic::SimulationDecision) -> String {
    decision
        .steps
        .iter()
        .map(|step| format!("{:?}", step.kind))
        .collect::<Vec<_>>()
        .join(" / ")
}

fn micros(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000_000.0
}

fn step(position: &HypotheticalPosition, action: &SimulationAction) -> HypotheticalPosition {
    match position.fork_after(action, 4_096).expect("step") {
        SimulationTransition::Complete { position, .. } => position,
        SimulationTransition::WorkLimit { .. } | SimulationTransition::Illegal { .. } => {
            panic!("a step fits the budget and is legal")
        }
    }
}

fn first_cast(position: &HypotheticalPosition) -> Option<SimulationAction> {
    position
        .legal_actions(64)
        .expect("actions")
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
}

fn puzzle_position(pack: &CardPack, scenario: &str) -> (HypotheticalPosition, PuzzleSetup) {
    let setup = bench_boards::setup(pack, scenario);
    let mut root = HypotheticalPosition::from_engine(bench_boards::engine_for(pack, &setup));
    // As the recipient search's roots are: identical lands pay as one class.
    if std::env::var_os("VIZIER_UNCERTIFIED").is_none() {
        root.certify_planning();
    }
    (root, setup)
}

/// Loops one operation alone for eight seconds, long enough to sample it.
fn run_loop(root: &HypotheticalPosition, mode: &str, pack: &CardPack) {
    let started = Instant::now();
    let mut runs = 0_u32;
    match mode {
        "enumerate-loop" => enumerate_loop(root),
        "node-loop" => node_loop(root),
        #[cfg(feature = "allocation-profiling")]
        "allocs" => allocations(root),
        "search-project-loop" => search_project_loop(root),
        "memo-loop" => memo_loop(root),
        "key-orders" => key_orders(root),
        "key-count" => key_count(root),
        "key-diff" => key_diff(root),
        "walk" => walk(root, pack),
        "prove-children" => {
            // Where a proof search spends its nodes: each root edge in the
            // order the search takes them, proven, refuted or unknown on its
            // own within a bounded budget.
            let objective = TurnObjective {
                player: PlayerId(1),
                last_turn: root.turn_ordinal(),
            };
            let position =
                ObjectivePosition::new(DecisionPosition::new(root.clone()), Some(objective));
            let edges = position
                .legal_actions(MAX_SIMULATION_ACTIONS)
                .expect("edges");
            println!("{} root edges", edges.actions.len());
            for decision in &edges.actions {
                let SearchTransition::Complete {
                    position: child, ..
                } = position.fork_after(decision, 4_096).expect("edge")
                else {
                    println!("  work limit: {}", describe(decision));
                    continue;
                };
                let started = Instant::now();
                let limits = ProofLimits {
                    max_nodes: std::env::var("VIZIER_CHILD_NODES")
                        .ok()
                        .and_then(|value| value.parse().ok())
                        .unwrap_or(2_000),
                    actions_per_node: MAX_SIMULATION_ACTIONS,
                    ..ProofLimits::default()
                };
                let report = prove(&child, PlayerId(1), limits).expect("proof search");
                println!(
                    "  {:?} nodes={} loops={} {:.2}s  {}",
                    report.value,
                    report.stats.nodes,
                    report.stats.cycle_exclusions,
                    started.elapsed().as_secs_f64(),
                    describe(decision),
                );
            }
        }
        "prove" => {
            let objective = TurnObjective {
                player: PlayerId(1),
                last_turn: root.turn_ordinal(),
            };
            let position =
                ObjectivePosition::new(DecisionPosition::new(root.clone()), Some(objective));
            let limits = ProofLimits {
                max_nodes: std::env::var("VIZIER_PROVE_NODES")
                    .ok()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(400_000),
                actions_per_node: MAX_SIMULATION_ACTIONS,
                ..ProofLimits::default()
            };
            let report = prove(&position, PlayerId(1), limits).expect("proof search");
            println!(
                "proof {:?} interrupted={} nodes={} transitions={} hits={} loops={} assumed={} line={} seconds={:.2}",
                report.value,
                report.interrupted,
                report.stats.nodes,
                report.stats.transitions,
                report.stats.cache_hits,
                report.stats.cycle_exclusions,
                report.stats.planning_steps,
                report.line.len(),
                started.elapsed().as_secs_f64(),
            );
            for decision in &report.line {
                println!("  {}", describe(decision));
            }
            let histogram: Vec<String> = report
                .nodes_by_ply
                .iter()
                .enumerate()
                .filter(|(_, (nodes, _))| *nodes > 0)
                .map(|(ply, (nodes, assumed))| format!("{ply}:{nodes}/{assumed}"))
                .collect();
            println!("expanded by ply (nodes/assumed): {}", histogram.join(" "));
            for (ply, costs) in report.costs_by_ply.iter().enumerate() {
                println!("ply {ply}: {} edges searched, in order:", costs.len());
                for (decision, nodes, value) in costs.iter().take(12) {
                    println!("  {nodes:6} {value:?} {}", describe(decision));
                }
            }
        }
        "commit-loop" => {
            // Walk the first announcement to its last step and loop that.
            let cast = first_cast(root).expect("a castable card");
            let mut position = step(root, &cast);
            let mut last = None;
            while position.announcement_pending() {
                let next = position
                    .legal_actions(64)
                    .expect("actions")
                    .actions
                    .into_iter()
                    .find(|action| {
                        !matches!(
                            action.kind,
                            SimulationActionKind::CancelPayment
                                | SimulationActionKind::CancelTarget
                                | SimulationActionKind::CancelChoice
                        )
                    })
                    .expect("a way forward");
                let after = step(&position, &next);
                if !after.announcement_pending() {
                    last = Some(next);
                    break;
                }
                position = after;
            }
            let last = last.expect("an announcement that completes");
            while started.elapsed() < Duration::from_secs(8) {
                black_box(step(&position, &last));
                runs += 1;
            }
            println!(
                "commit {:?}: {:.0}us",
                last.kind,
                micros(started.elapsed() / runs)
            );
        }
        "project-loop" => {
            // Loop the projection of the first payment prompt, on a fresh
            // clone each time since a position keeps its projection.
            let cast = first_cast(root).expect("a castable card");
            let (mut previous, mut last) = (root.clone(), cast);
            loop {
                let position = step(&previous, &last);
                let actions = position.legal_actions(64).expect("actions").actions;
                if !position.announcement_pending()
                    || actions
                        .iter()
                        .any(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
                {
                    break;
                }
                let next = actions
                    .into_iter()
                    .find(|action| {
                        !matches!(
                            action.kind,
                            SimulationActionKind::CancelPayment
                                | SimulationActionKind::CancelTarget
                                | SimulationActionKind::CancelChoice
                        )
                    })
                    .expect("a way forward");
                previous = position;
                last = next;
            }
            // A step never projected: each iteration projects a fresh clone.
            let template = step(&previous, &last);
            while started.elapsed() < Duration::from_secs(8) {
                black_box(
                    template
                        .clone()
                        .legal_actions(64)
                        .expect("actions")
                        .actions
                        .len(),
                );
                runs += 1;
            }
            println!(
                "payment projection: {:.0}us",
                micros(started.elapsed() / runs)
            );
        }
        "cast-loop" => {
            let cast = first_cast(root).expect("a castable card");
            while started.elapsed() < Duration::from_secs(8) {
                black_box(root.fork_after(&cast, 4_096).expect("cast"));
                runs += 1;
            }
            println!(
                "cast {:?}: {:.0}us",
                cast.kind,
                micros(started.elapsed() / runs)
            );
        }
        other => panic!(
            "unknown mode {other}; use node-loop, enumerate-loop, cast-loop, commit-loop, project-loop, prove, prove-children, key-orders or walk"
        ),
    }
}

/// One search node as the runner pays it: fork on a pass, the child's
/// legal actions, its transposition key and its evaluation, on a fresh
/// child each time.
/// What one node allocates, by part: the fork, a pass transition, the
/// child's projection and its key. Needs the `allocation-profiling` feature.
#[cfg(feature = "allocation-profiling")]
fn allocations(root: &HypotheticalPosition) {
    use vizier_magic::performance::allocation::count;
    let pass = SimulationAction {
        player: root.actor(),
        kind: SimulationActionKind::Pass,
    };
    // Warm every pooled buffer first. Counting a cold call measures the
    // pool being filled rather than a node paying for it, which is how the
    // key's pooling first read as no change at all.
    {
        let warm = step(root, &pass);
        black_box(warm.legal_actions(64).expect("actions").actions.len());
        black_box(warm.transposition_key());
    }
    let (_, fork_count, fork_bytes) = count(|| black_box(root.fork()));
    let (child, step_count, step_bytes) = count(|| step(root, &pass));
    let (_, project_count, project_bytes) =
        count(|| black_box(child.legal_actions(64).expect("actions").actions.len()));
    let (_, key_count, key_bytes) = count(|| black_box(child.transposition_key()));
    println!(
        "allocations per node: fork {fork_count} ({fork_bytes} bytes), transition {step_count} \
         ({step_bytes} bytes), projection {project_count} ({project_bytes} bytes), key \
         {key_count} ({key_bytes} bytes)"
    );
}

fn enumerate_loop(root: &HypotheticalPosition) {
    let started = Instant::now();
    let mut runs = 0_u32;
    while started.elapsed() < Duration::from_secs(8) {
        black_box(root.decisions(64, 4_096).expect("decisions").edges.len());
        runs += 1;
    }
    println!("enumeration: {:.0}us", micros(started.elapsed() / runs));
}

fn node_loop(root: &HypotheticalPosition) {
    let pass = SimulationAction {
        player: root.actor(),
        kind: SimulationActionKind::Pass,
    };
    let started = Instant::now();
    let mut runs = 0_u32;
    while started.elapsed() < Duration::from_secs(8) {
        let child = step(root, &pass);
        black_box(child.legal_actions(64).expect("actions").actions.len());
        black_box(child.transposition_key());
        black_box(child.observe_for_evaluation(PlayerId(1)));
        runs += 1;
    }
    println!("node: {:.0}us", micros(started.elapsed() / runs));
}

/// One search projection as every node pays it, on a warm memo: a
/// never-projected child, cloned before each projection since a position
/// keeps its own.
fn search_project_loop(root: &HypotheticalPosition) {
    let pass = SimulationAction {
        player: root.actor(),
        kind: SimulationActionKind::Pass,
    };
    let template = step(root, &pass);
    black_box(template.clone().legal_actions(64).expect("actions"));
    #[cfg(feature = "runtime-profiling")]
    vizier_magic::state::profile::bench::begin();
    let started = Instant::now();
    let mut runs = 0_u32;
    while started.elapsed() < Duration::from_secs(4) {
        black_box(template.clone().legal_actions(64).expect("actions"));
        runs += 1;
    }
    println!(
        "search projection: {:.1}us",
        micros(started.elapsed() / runs)
    );
    #[cfg(feature = "runtime-profiling")]
    {
        let spans = vizier_magic::state::profile::bench::spans();
        let _ = vizier_magic::state::profile::bench::finish();
        let mut spans = spans;
        spans.sort_by_key(|(_, _, _, _, self_nanos)| std::cmp::Reverse(*self_nanos));
        for (name, nanos, count, lookups, self_nanos) in spans {
            println!(
                "  {name:26} self {:7.2}us  of {:7.2}us  {:6.2} entries  {:7.1} lookups",
                self_nanos as f64 / 1_000.0 / f64::from(runs),
                nanos as f64 / 1_000.0 / f64::from(runs),
                count as f64 / f64::from(runs),
                lookups as f64 / f64::from(runs)
            );
        }
    }
}

/// A memo hit as every projection pays it: the shared characteristics of
/// each permanent, warm.
fn memo_loop(root: &HypotheticalPosition) {
    let engine = root.engine();
    let battlefield = engine
        .state()
        .objects()
        .iter()
        .filter_map(|(id, object)| {
            matches!(object.role, vizier_magic::state::ObjectRole::Permanent(_)).then_some(id)
        })
        .collect::<Vec<_>>();
    for object in &battlefield {
        black_box(engine.current_characteristics_shared(*object).ok());
    }
    let started = Instant::now();
    let mut hits = 0_u64;
    while started.elapsed() < Duration::from_secs(4) {
        for object in &battlefield {
            black_box(engine.current_characteristics_shared(*object).ok());
        }
        hits += battlefield.len() as u64;
    }
    println!(
        "memo hit: {:.0}ns over {} permanents",
        started.elapsed().as_nanos() as f64 / hits as f64,
        battlefield.len()
    );
}

#[cfg(feature = "runtime-profiling")]
fn print_counts(root: &HypotheticalPosition, pack: &CardPack, setup: &PuzzleSetup) {
    use vizier_magic::state::profile::bench;
    let pass = SimulationAction {
        player: root.actor(),
        kind: SimulationActionKind::Pass,
    };
    bench::begin();
    let decisions = root.decisions(64, 4_096).expect("decisions");
    let counts = bench::finish();
    let steps: usize = decisions
        .edges
        .iter()
        .map(|edge| edge.decision.steps.len())
        .sum();
    println!(
        "one enumeration: {} edges, {steps} steps",
        decisions.edges.len()
    );
    for (name, count) in counts {
        println!("  {name}={count}");
    }
    // A position never projected, built before the count starts: the count
    // is the projection's alone.
    let fresh = HypotheticalPosition::from_engine(bench_boards::engine_for(pack, setup));
    bench::begin();
    let _ = fresh.legal_actions(64);
    println!("one fresh projection:");
    for (name, count) in bench::finish() {
        println!("  {name}={count}");
    }
    bench::begin();
    let _ = root.fork_after(&pass, 4_096);
    println!("one pass transition:");
    for (name, count) in bench::finish() {
        println!("  {name}={count}");
    }
}

fn print_primitives(root: &HypotheticalPosition, scenario: &str) {
    let pass = SimulationAction {
        player: root.actor(),
        kind: SimulationActionKind::Pass,
    };
    let fork = time(200, || {
        black_box(root.fork());
    });
    let key = time(200, || {
        let position = root.fork();
        black_box(position.transposition_key());
    });
    let transition = time(200, || {
        black_box(step(root, &pass));
    });
    let actions = time(200, || {
        black_box(root.legal_actions(64).expect("actions").actions.len());
    });
    let edges = root.decisions(64, 4_096).expect("decisions").edges.len();
    let decisions = time(20, || {
        black_box(root.decisions(64, 4_096).expect("decisions").edges.len());
    });
    let evaluation = time(200, || {
        black_box(root.observe_for_evaluation(PlayerId(1)));
    });
    println!("board={scenario} edges={edges}");
    println!(
        "fork={:.1}us key={:.1}us transition={:.1}us actions={:.1}us decisions={:.1}us ({:.1}us per edge) evaluation={:.1}us",
        micros(fork),
        micros(key.saturating_sub(fork)),
        micros(transition.saturating_sub(fork)),
        micros(actions),
        micros(decisions),
        micros(decisions) / edges.max(1) as f64,
        micros(evaluation),
    );
}

/// The steps of one announcement: the cast, each prompt's projection and
/// answer, each source paid, the commit.
fn print_announcement(root: &HypotheticalPosition) {
    let Some(cast) = first_cast(root) else {
        return;
    };
    let cast_step = time(100, || {
        black_box(step(root, &cast));
    });
    let mut position = step(root, &cast);
    let mut trail = vec![("cast", cast_step)];
    for _ in 0..8 {
        if !position.announcement_pending() {
            break;
        }
        let fresh = position.clone();
        let projection = time(100, || {
            black_box(
                fresh
                    .clone()
                    .legal_actions(64)
                    .expect("actions")
                    .actions
                    .len(),
            );
        });
        let actions = position.legal_actions(64).expect("actions").actions;
        let next = actions
            .iter()
            .find(|action| {
                !matches!(
                    action.kind,
                    SimulationActionKind::CancelPayment
                        | SimulationActionKind::CancelTarget
                        | SimulationActionKind::CancelChoice
                )
            })
            .cloned()
            .expect("a way forward");
        let name = match next.kind {
            SimulationActionKind::ChooseTarget(_) | SimulationActionKind::ChooseTargets(_) => {
                "target"
            }
            SimulationActionKind::ChooseVariables(_) => "x",
            SimulationActionKind::PaySource { .. } => "pay",
            SimulationActionKind::CommitPayment => "commit",
            _ => "other",
        };
        let answer = time(100, || {
            black_box(step(&position, &next));
        });
        trail.push(("project", projection));
        trail.push((name, answer));
        position = step(&position, &next);
    }
    println!(
        "announcement steps: {}",
        trail
            .iter()
            .map(|(name, duration)| format!("{name}={:.0}us", micros(*duration)))
            .collect::<Vec<_>>()
            .join(" ")
    );
}

fn print_search(root: HypotheticalPosition, pack: CardPack, nodes: u64) {
    let evaluator = MaterialEvaluator::new(pack);
    let objective = TurnObjective {
        player: PlayerId(1),
        last_turn: root.turn_ordinal(),
    };
    let position = ObjectivePosition::new(DecisionPosition::new(root), Some(objective));
    let limits = SearchLimits {
        max_depth: 8,
        max_nodes: nodes,
        max_rules_work: 10_000_000,
        work_per_transition: 4_096,
        actions_per_node: 64,
        table_entries: 65_536,
        deadline: None,
    };
    let started = Instant::now();
    #[cfg(feature = "runtime-profiling")]
    let cpu_started = vizier_magic::state::profile::cpu_now();
    #[cfg(feature = "runtime-profiling")]
    vizier_magic::state::profile::bench::begin();
    let report = belief_minimax(&[position], &evaluator, PlayerId(1), limits).expect("search");
    #[cfg(feature = "runtime-profiling")]
    let cpu_elapsed = vizier_magic::state::profile::cpu_now().saturating_sub(cpu_started);
    #[cfg(feature = "runtime-profiling")]
    {
        let spans = vizier_magic::state::profile::bench::spans();
        let counters = vizier_magic::state::profile::bench::finish();
        let nodes = report.stats.nodes.max(1) as f64;
        let counter = |wanted: &str| {
            counters
                .iter()
                .find(|(name, _)| *name == wanted)
                .map_or(0, |(_, value)| *value)
        };
        // How good the move ordering is, which in alpha-beta is most of what
        // decides how many nodes a depth costs.
        let cutoffs = counter("cutoffs").max(1);
        println!(
            "ordering: {} of {} cutoffs on the first action tried ({:.0}%), \
             {:.2} actions tried a cutoff",
            counter("first-action cutoffs"),
            counter("cutoffs"),
            100.0 * counter("first-action cutoffs") as f64 / cutoffs as f64,
            counter("actions tried to a cutoff") as f64 / cutoffs as f64,
        );
        // Sorted by self time: inclusive time nests, so reading it as a
        // breakdown credits the outermost span with everything beneath it.
        println!("spans per node, by self time:");
        let mut spans = spans;
        spans.sort_by_key(|(_, _, _, _, self_nanos)| std::cmp::Reverse(*self_nanos));
        for (name, nanos, count, lookups, self_nanos) in spans {
            if self_nanos as f64 / 1_000.0 / nodes < 0.5 {
                continue;
            }
            println!(
                "  {name:26} self {:7.1}us  of {:7.1}us  {:6.2} entries/node                   {:7.1} lookups/node",
                self_nanos as f64 / 1_000.0 / nodes,
                nanos as f64 / 1_000.0 / nodes,
                count as f64 / nodes,
                lookups as f64 / nodes
            );
        }
    }
    let elapsed = started.elapsed();
    let stats = report.stats;
    #[cfg(feature = "runtime-profiling")]
    println!(
        "cpu seconds={:.2} cpu_us_per_node={:.0}",
        cpu_elapsed.as_secs_f64(),
        micros(cpu_elapsed) / stats.nodes.max(1) as f64,
    );
    println!(
        "search depth={} nodes={} transitions={} hits={} cutoffs={} seconds={:.2} nodes_per_second={:.0} us_per_node={:.0}",
        report.completed_depth,
        stats.nodes,
        stats.transitions,
        stats.cache_hits,
        stats.cutoffs,
        elapsed.as_secs_f64(),
        stats.nodes as f64 / elapsed.as_secs_f64(),
        micros(elapsed) / stats.nodes.max(1) as f64,
    );
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let scenario = arguments.first().map_or("t25", String::as_str);
    let nodes: u64 = arguments
        .get(1)
        .map_or(3_000, |value| value.parse().expect("node count"));
    let pack = bench_boards::pack();
    let _verification = std::env::var_os("VIZIER_VERIFY_MEMOS").map(|_| {
        println!("memo verification on: characteristic answers are checked per mutation epoch");
        vizier_magic::state::MemoVerification::enter()
    });
    let (root, setup) = puzzle_position(&pack, scenario);
    if let Some(mode) = arguments.get(2) {
        run_loop(&root, mode, &pack);
        return;
    }
    #[cfg(feature = "runtime-profiling")]
    print_counts(&root, &pack, &setup);
    #[cfg(not(feature = "runtime-profiling"))]
    let _ = &setup;
    print_primitives(&root, scenario);
    print_announcement(&root);
    print_search(root, pack, nodes);
}
