//! Repeatable native smoke/throughput experiment for the independent bot engine.
//! Run with `cargo run --release -p vizier-magic --example bot_search`.

use std::hint::black_box;
use std::time::{Duration, Instant};

use vizier_core::{MatchId, PlayerId};
use vizier_magic::bot_search::{MaterialEvaluator, SearchLimits, minimax, sample_hypothesis};
use vizier_magic::{
    CardPack, HypotheticalPosition, MagicEngine, ObservedSimulationPosition, SimulationDecklist,
};

const PACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/analysis/printed-combat.vzc"
));

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let started = Instant::now();
    let pack = CardPack::from_artifact(PACK)?;
    let pack_time = started.elapsed();
    let forest = pack
        .id_for_oracle("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6")
        .ok_or("forest fixture")?;
    let bears = pack
        .id_for_oracle("14c8f55d-d177-4c25-a931-ebeb9e6062a0")
        .ok_or("bear fixture")?;
    let mut deck = [forest, bears].repeat(18);
    deck.extend([forest, forest, bears, forest]);
    let decks = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .map(|player| SimulationDecklist {
            player,
            definitions: deck.clone(),
        })
        .collect::<Vec<_>>();
    let live = MagicEngine::new_with_opening_hands(
        MatchId([1; 16]),
        [2; 32],
        pack.clone(),
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        4,
    )?;
    let before = live.state().canonical_hash();
    let observation = live.observe_for_simulation(PlayerId(1))?;
    let observed = ObservedSimulationPosition::import(pack.clone(), observation.clone())?;
    let evaluator = MaterialEvaluator::new(pack.clone());
    let limits = SearchLimits {
        max_depth: 3,
        max_nodes: 1_000,
        ..SearchLimits::default()
    };
    let mut imports = Vec::new();
    let mut searches = Vec::new();
    let mut nodes = 0;
    let mut transitions = 0;
    let mut work = 0;
    let mut interruptions = 0;
    let mut truncated = 0;
    let mut hits = 0;
    let mut depths = Vec::new();
    for id in 1..=25 {
        let started = Instant::now();
        let hypothesis = sample_hypothesis(&pack, &observation, &decks, [9; 32], id)?;
        let world = observed.materialize(&hypothesis)?;
        imports.push(started.elapsed());
        if id == 1 {
            probe_operations(&world)?;
        }
        let started = Instant::now();
        let report = minimax(&world, &evaluator, PlayerId(1), limits)?;
        searches.push(started.elapsed());
        nodes += report.stats.nodes;
        transitions += report.stats.transitions;
        work += report.stats.rules_work;
        hits += report.stats.cache_hits;
        interruptions += u32::from(report.interrupted);
        truncated += u32::from(report.truncated_actions);
        depths.push(report.completed_depth);
        if report.action.is_none() {
            return Err("no usable root action".into());
        }
    }
    if before != live.state().canonical_hash() {
        return Err("live game changed".into());
    }
    let total_search: Duration = searches.iter().sum();
    println!("profile=printed-combat-v1 samples=25 deck_cards=40 depth=3 nodes_per_search=1000");
    println!("cardpack_load_ms={:.3}", pack_time.as_secs_f64() * 1_000.0);
    print_distribution("sample_and_materialize", &mut imports);
    print_distribution("search", &mut searches);
    println!("nodes={nodes} transitions={transitions} charged_rules_work={work} cache_hits={hits}");
    println!(
        "interruptions={interruptions} truncated_action_sets={truncated} completed_depths={depths:?}"
    );
    println!(
        "nodes_per_second={:.1} transitions_per_second={:.1}",
        f64::from(u32::try_from(nodes)?) / total_search.as_secs_f64(),
        f64::from(u32::try_from(transitions)?) / total_search.as_secs_f64()
    );
    Ok(())
}

fn probe_operations(world: &HypotheticalPosition) -> Result<(), Box<dyn std::error::Error>> {
    let actions = world.legal_actions(64)?;
    let first = actions.actions.first().ok_or("missing benchmark action")?;
    probe("observe", || world.observe(PlayerId(1)));
    probe("actor", || world.actor());
    probe("legal_actions", || world.legal_actions(64));
    probe("information_key", || world.information_key(PlayerId(1)));
    probe("transposition_key", || world.transposition_key());
    probe("fork", || world.fork());
    probe("fork_after", || world.fork_after(first, 1_000));
    Ok(())
}

fn probe<T>(label: &str, mut operation: impl FnMut() -> T) {
    let started = Instant::now();
    for _ in 0..100 {
        black_box(operation());
    }
    println!(
        "{label}_us={:.3}",
        started.elapsed().as_secs_f64() * 10_000.0
    );
}

fn print_distribution(label: &str, values: &mut [Duration]) {
    values.sort_unstable();
    println!(
        "{label}_ms p50={:.3} p95={:.3} max={:.3}",
        values[values.len() / 2].as_secs_f64() * 1_000.0,
        values[(values.len() * 95 / 100).min(values.len() - 1)].as_secs_f64() * 1_000.0,
        values.last().unwrap().as_secs_f64() * 1_000.0
    );
}
