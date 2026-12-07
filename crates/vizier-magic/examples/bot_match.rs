//! Closed-loop experiment: rebuild every bot decision from permitted facts.
//! Run `cargo run --release -p vizier-magic --example bot_match -- [moves] [depth] [samples] [printed|tap-damage|targeted-spells] [nodes]`.
//! Set `VIZIER_BOT_CAPTURE_DIR` to a new directory for bounded diagnostic captures.

#[path = "support/bot_match_diagnostics.rs"]
mod diagnostics;
#[cfg(test)]
#[path = "support/bot_match_setup_tests.rs"]
mod setup_tests;

use std::collections::{BTreeMap, VecDeque};
use std::error::Error;
use std::time::{Duration, Instant};

use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic::bot_search::{
    BeliefSearchReport, MaterialEvaluator, PrototypePolicyPosition, SearchLimits, belief_minimax,
    sample_hypothesis,
};
use vizier_magic::{
    CardPack, MagicEngine, MagicOutcome, ObservedSimulationPosition, SimulationAction,
    SimulationDecklist, SimulationProfileId, SimulationRoot,
};

const PACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/analysis/printed-combat.vzc"
));
const DAMAGE_PACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/analysis/fixed-tap-damage.vzc"
));
const SPELL_PACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/analysis/targeted-spells.vzc"
));
const SETUP_MATCH_BYTE: u8 = 51;
const SETUP_SEED_BYTE: u8 = 52;
const OPENING_HAND: usize = 7;

struct Config {
    moves: u64,
    depth: u16,
    samples: usize,
    profile: SimulationProfileId,
    nodes: u64,
    rules_work: u64,
}

struct SearchContext {
    pack: CardPack,
    decks: Vec<SimulationDecklist>,
    evaluator: MaterialEvaluator,
    profile: SimulationProfileId,
    capture: Option<diagnostics::Capture>,
}

#[derive(Default)]
struct Metrics {
    imports: Vec<Duration>,
    searches: Vec<Duration>,
    nodes: u64,
    rules_work: u64,
    planning_steps: u64,
    cycle_exclusions: u64,
    interruptions: u64,
    truncated: u64,
    unscored: u64,
    actions: BTreeMap<&'static str, u64>,
    observed_roots: BTreeMap<Hash256, u8>,
    recent_actions: VecDeque<&'static str>,
    previous_accepted: Option<diagnostics::AcceptedAction>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let config = config()?;
    let bytes = match config.profile {
        SimulationProfileId::DeclaredTargetedSpellsV1 => SPELL_PACK,
        SimulationProfileId::DeclaredTapDamageV1 => DAMAGE_PACK,
        _ => PACK,
    };
    let pack = CardPack::from_artifact(bytes)?;
    let capture = diagnostics::Capture::from_env(bytes, &config, pack.canonical_hash())?;
    let (mut live, decks) = setup(&pack, config.profile)?;
    let evaluator = MaterialEvaluator::new(pack.clone());
    let context = SearchContext {
        pack,
        decks,
        evaluator,
        profile: config.profile,
        capture,
    };
    let mut metrics = Metrics::default();
    println!(
        "profile={:?} setup=production-shuffled setup_seed=[{SETUP_SEED_BYTE};32] setup_match_id=[{SETUP_MATCH_BYTE};16] fresh_root_each_decision=true opening_choices=true opening_hand={OPENING_HAND} policy=prototype-v6 depth={} samples={} max_decisions={} max_nodes={} max_rules_work={}",
        config.profile, config.depth, config.samples, config.moves, config.nodes, config.rules_work
    );
    if context.capture.is_some() {
        println!("diagnostic_capture=true search_timings_include_instrumentation=true");
    }
    for index in 1..=config.moves {
        if let Some(terminal) = live.project(PlayerId(1)).terminal {
            println!(
                "completed=true decisions={} winners={:?} reason={:?}",
                index - 1,
                terminal.winners,
                terminal.reason
            );
            summarize(&mut metrics);
            return Ok(());
        }
        if let Err(error) = decide(&mut live, &context, (&config, index), &mut metrics) {
            let view = live.project(PlayerId(1));
            eprintln!(
                "completed=false decision={index} turn={} phase={:?} step={:?} priority={:?}: {error}",
                view.turn.ordinal, view.turn.phase, view.turn.step, view.priority.holder
            );
            summarize(&mut metrics);
            return Err(error);
        }
        if index % 25 == 0 {
            let view = live.project(PlayerId(1));
            println!(
                "decisions={index} turn={} life={:?} board={:?}",
                view.turn.ordinal,
                view.players
                    .iter()
                    .map(|player| player.life)
                    .collect::<Vec<_>>(),
                view.battlefield
                    .iter()
                    .map(|card| (card.controller, card.definition))
                    .collect::<Vec<_>>()
            );
        }
    }
    summarize(&mut metrics);
    Err("decision budget exhausted before a terminal result".into())
}

fn decide(
    live: &mut MagicEngine,
    context: &SearchContext,
    run: (&Config, u64),
    metrics: &mut Metrics,
) -> Result<(), Box<dyn Error>> {
    let before = live.state().canonical_hash();
    let started = Instant::now();
    let SearchContext {
        pack,
        decks,
        evaluator,
        profile,
        capture,
    } = context;
    let root = current_root(live, decks, *profile)?;
    let observation = root.observation();
    let player = observation.viewer;
    let observed = ObservedSimulationPosition::import(pack.clone(), observation.clone())?;
    let (config, index) = run;
    let mut seed = [17; 32]; // Bot-owned, unrelated to the live engine's random seed.
    seed[..4].copy_from_slice(&player.0.to_le_bytes());
    let mut assumptions = Vec::new();
    let worlds = (1..=config.samples)
        .map(|id| {
            let hypothesis = sample_hypothesis(pack, observation, decks, seed, u64::try_from(id)?)?;
            let result = observed.materialize(&hypothesis);
            if let Err(error) = &result {
                eprintln!(
                    "failed hypothetical import {id}: {error}\npermitted={observation:#?}\nassumed={hypothesis:#?}"
                );
            }
            if capture.is_some() {
                assumptions.push(hypothesis);
            }
            Ok(PrototypePolicyPosition::new(result?))
        })
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
    metrics.imports.push(started.elapsed());
    let visits = metrics
        .observed_roots
        .entry(worlds[0].position().information_key(player))
        .or_default();
    *visits += 1;
    let visits = *visits;
    if visits > 4 {
        return Err("deterministic policy revisited the same permitted root five times".into());
    }
    let started = Instant::now();
    let limits = SearchLimits {
        max_depth: config.depth,
        max_nodes: config.nodes,
        max_rules_work: config.rules_work,
        ..SearchLimits::default()
    };
    let (report, traces) = if capture.is_some() {
        diagnostics::search_with_trace(&worlds, evaluator, player, limits)?
    } else {
        (
            belief_minimax(&worlds, evaluator, player, limits)?,
            Vec::new(),
        )
    };
    if index <= 16 || report.interrupted || visits > 1 {
        trace_decision(index, visits, &report);
    }
    metrics.searches.push(started.elapsed());
    metrics.nodes += report.stats.nodes;
    metrics.rules_work += report.stats.rules_work;
    metrics.planning_steps += report.stats.planning_steps;
    metrics.cycle_exclusions += report.stats.cycle_exclusions;
    metrics.interruptions += u64::from(report.interrupted);
    metrics.truncated += u64::from(report.truncated_actions);
    metrics.unscored += u64::from(report.completed_depth == 0);
    if let Some(capture) = capture {
        capture.record(&diagnostics::Decision {
            index,
            visits,
            observation,
            decks,
            hypotheses: &assumptions,
            seed,
            worlds: &worlds,
            limits,
            report: &report,
            traces: &traces,
            previous_accepted: metrics.previous_accepted.as_ref(),
        })?;
    }
    if report.no_progress {
        return Err("search found only certified planning cycles".into());
    }
    if report.completed_depth == 0 {
        return Err("no root action completed a common scored horizon".into());
    }
    let action = report.action.ok_or("search returned no root action")?;
    *metrics
        .actions
        .entry(action_label(&action.kind))
        .or_default() += 1;
    if metrics.recent_actions.len() == 12 {
        metrics.recent_actions.pop_front();
    }
    metrics.recent_actions.push_back(action_label(&action.kind));
    if live.state().canonical_hash() != before {
        return Err("search mutated the authoritative match".into());
    }
    let dispatch = root.prepare_dispatch(
        live,
        &action,
        (
            ActorId(u64::from(player.0)),
            ClientCommandId(100_000 + index),
        ),
    );
    if let Err(error) = &dispatch {
        eprintln!("live binding rejected {action:?}: {error}\npermitted={observation:#?}");
    }
    let (meta, command) = dispatch?;
    match live.submit(meta, command) {
        MagicOutcome::Committed(_)
        | MagicOutcome::DecisionAborted
        | MagicOutcome::Suspended(_)
        | MagicOutcome::SuspendedPayment(_)
        | MagicOutcome::SuspendedObjectGroup(_) => {
            if capture.is_some() {
                metrics.previous_accepted = Some(diagnostics::AcceptedAction {
                    decision: index,
                    action,
                });
            }
            Ok(())
        }
        other => Err(format!("live dispatch did not accept {action:?}: {other:?}").into()),
    }
}

fn trace_decision(index: u64, visits: u8, report: &BeliefSearchReport<SimulationAction>) {
    println!(
        "decision={index} visits={visits} depth={} interrupted={} truncated={} nodes={} work={} action={:?}",
        report.completed_depth,
        report.interrupted,
        report.truncated_actions,
        report.stats.nodes,
        report.stats.rules_work,
        report.action.as_ref().map(|action| &action.kind)
    );
    for candidate in &report.candidates {
        println!(
            "  candidate={:?} sum={} range={}..{}",
            candidate.action.kind,
            candidate.score_sum,
            candidate.worst.value(),
            candidate.best.value()
        );
    }
}

fn current_root(
    live: &MagicEngine,
    decks: &[SimulationDecklist],
    profile: SimulationProfileId,
) -> Result<SimulationRoot, Box<dyn Error>> {
    let one = live.simulation_root_with_profile(PlayerId(1), decks, profile);
    if let Ok(root) = one {
        return Ok(root);
    }
    let two = live.simulation_root_with_profile(PlayerId(2), decks, profile);
    if let Ok(root) = two {
        return Ok(root);
    }
    Err(format!(
        "no admitted acting root: player1={:?}, player2={:?}",
        one.err(),
        two.err()
    )
    .into())
}

fn setup(
    pack: &CardPack,
    profile: SimulationProfileId,
) -> Result<(MagicEngine, Vec<SimulationDecklist>), Box<dyn Error>> {
    let forest = pack
        .id_for_oracle("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6")
        .ok_or("forest")?;
    let bears = pack
        .id_for_oracle("14c8f55d-d177-4c25-a931-ebeb9e6062a0")
        .ok_or("bears")?;
    let deck = if profile == SimulationProfileId::DeclaredTargetedSpellsV1 {
        targeted_deck(pack)?
    } else if profile == SimulationProfileId::DeclaredTapDamageV1 {
        let island = pack
            .id_for_oracle("b2c6aa39-2d2a-459c-a555-fb48ba993373")
            .ok_or("island")?;
        let pinger = pack
            .id_for_oracle("5e961d15-5972-4e4b-9385-1cd7cd7c6bbe")
            .ok_or("pinger")?;
        let treefolk = pack
            .id_for_oracle("b7c0bb85-fb87-4c73-bc1b-7b4dc763c7e8")
            .ok_or("treefolk")?;
        let mut deck = [island, forest, bears, island, pinger, forest, treefolk].repeat(5);
        deck.extend([island, forest, bears, pinger, island]);
        deck
    } else {
        let mut deck = [forest, bears].repeat(18);
        deck.extend([forest, forest, bears, forest]);
        deck
    };
    let decks = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .map(|player| SimulationDecklist {
            player,
            definitions: deck.clone(),
        })
        .collect();
    let live = MagicEngine::new_shuffled_complete_match(
        MatchId([SETUP_MATCH_BYTE; 16]),
        [SETUP_SEED_BYTE; 32],
        pack.clone(),
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        OPENING_HAND,
    )?;
    Ok((live, decks))
}

fn config() -> Result<Config, Box<dyn Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let profile = match args.get(3).map(String::as_str) {
        None | Some("printed") => SimulationProfileId::DeclaredPrintedCombatV1,
        Some("tap-damage") => SimulationProfileId::DeclaredTapDamageV1,
        Some("targeted-spells") => SimulationProfileId::DeclaredTargetedSpellsV1,
        Some(_) => {
            return Err("unknown profile: use printed, tap-damage or targeted-spells".into());
        }
    };
    let nodes = args.get(4).map(|s| s.parse()).transpose()?.unwrap_or(
        if profile == SimulationProfileId::DeclaredTargetedSpellsV1 {
            1024_u64
        } else {
            512
        },
    );
    let config = Config {
        moves: args.first().map(|s| s.parse()).transpose()?.unwrap_or(3000),
        depth: args.get(1).map(|s| s.parse()).transpose()?.unwrap_or(3),
        samples: args.get(2).map(|s| s.parse()).transpose()?.unwrap_or(2),
        profile,
        nodes,
        rules_work: nodes.checked_mul(40).ok_or("rules work budget overflow")?,
    };
    if args.len() > 5
        || !(1..=5000).contains(&config.moves)
        || !(1..=8).contains(&config.depth)
        || !(1..=8).contains(&config.samples)
        || !(1..=32_000).contains(&config.nodes)
    {
        return Err("bounds: 1..5000 decisions, 1..8 depth, 1..8 samples, 1..32000 nodes".into());
    }
    Ok(config)
}

fn targeted_deck(pack: &CardPack) -> Result<Vec<vizier_content_magic::CardDefId>, Box<dyn Error>> {
    let mut deck = Vec::with_capacity(40);
    for (oracle, count) in [
        ("b2c6aa39-2d2a-459c-a555-fb48ba993373", 8), // Island
        ("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6", 6), // Forest
        ("a3fb7228-e76b-4e96-a40e-20b5fed75685", 6), // Mountain
        ("14c8f55d-d177-4c25-a931-ebeb9e6062a0", 6), // Grizzly Bears
        ("b7c0bb85-fb87-4c73-bc1b-7b4dc763c7e8", 2), // Ironroot Treefolk
        ("5e961d15-5972-4e4b-9385-1cd7cd7c6bbe", 4), // Prodigal Sorcerer
        ("4457ed35-7c10-48c8-9776-456485fdf070", 4), // Lightning Bolt
        ("cc187110-1148-4090-bbb8-e205694a39f5", 2), // Counterspell
        ("00000000-0000-0000-0000-00000000a801", 2), // Authored sorcery fixture
    ] {
        let definition = pack
            .id_for_oracle(oracle)
            .ok_or("targeted deck definition")?;
        deck.extend(std::iter::repeat_n(definition, count));
    }
    Ok(deck)
}

fn summarize(metrics: &mut Metrics) {
    distribution("import", &mut metrics.imports);
    distribution("search", &mut metrics.searches);
    println!(
        "nodes={} rules_work={} interrupted={} truncated={} unscored={}",
        metrics.nodes,
        metrics.rules_work,
        metrics.interruptions,
        metrics.truncated,
        metrics.unscored
    );
    println!("actions={:?}", metrics.actions);
    println!(
        "planning_steps={} cycle_exclusions={}",
        metrics.planning_steps, metrics.cycle_exclusions
    );
    println!("recent_actions={:?}", metrics.recent_actions);
}

fn action_label(action: &vizier_magic::SimulationActionKind) -> &'static str {
    use vizier_magic::SimulationActionKind as Action;
    match action {
        Action::PlayLand(_) => "land",
        Action::Cast(_) => "cast",
        Action::Attack { attackers, .. } if attackers.is_empty() => "attack-none",
        Action::Attack { .. } => "attack",
        Action::Block(_) => "block",
        Action::Damage(_) => "damage",
        Action::SelectCards(_) => "select",
        Action::PaySource { .. } => "pay-source",
        Action::CommitPayment => "commit-payment",
        Action::CancelPayment => "cancel-payment",
        Action::ActivateMana { .. } => "float-mana",
        Action::ActivateAbility { .. } => "activate",
        Action::ChooseTarget(_) => "target",
        Action::CancelTarget => "cancel-target",
        Action::Pass => "pass",
        Action::Keep => "keep",
        Action::Mulligan => "mulligan",
        // Prompt answers outside V8's admitted profiles.
        _ => "prompt",
    }
}

fn distribution(label: &str, samples: &mut [Duration]) {
    if samples.is_empty() {
        return;
    }
    samples.sort_unstable();
    println!(
        "{label}_ms p50={:.3} p95={:.3} max={:.3}",
        samples[samples.len() / 2].as_secs_f64() * 1000.0,
        samples[(samples.len() * 95 / 100).min(samples.len() - 1)].as_secs_f64() * 1000.0,
        samples[samples.len() - 1].as_secs_f64() * 1000.0,
    );
}
