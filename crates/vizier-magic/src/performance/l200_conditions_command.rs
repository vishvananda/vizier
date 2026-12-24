use std::{collections::BTreeMap, hint::black_box, time::Instant};

use serde::Serialize;
use vizier_core::{ActorId, ClientCommandId, PlayerId};

use crate::performance::stats::{DurationSummary, summarize};
use crate::performance::{PerformanceConfig, PerformanceError, workload_error};
use crate::state::{MagicState, OpeningHandStatus, PhaseKind, PriorityState, profile};
use crate::{
    CardPack, CommandOrigin, ExecutionMode, MagicCommand, MagicCommandMeta, MagicEngine,
    MagicEngineRecord, MagicOutcome, VisibleActionKind,
};

#[derive(Debug, Serialize)]
pub(super) struct ConditionalCommandReport {
    checked_production_equivalent: bool,
    replay_equivalent: bool,
    priority_pass: DurationSummary,
    priority_pass_counters: profile::TransitionCounts,
    projection: DurationSummary,
    projection_counters: profile::TransitionCounts,
}

pub(super) fn run(
    config: &PerformanceConfig,
    pack: &CardPack,
    state: &MagicState,
) -> Result<ConditionalCommandReport, PerformanceError> {
    let engine = build_engine(pack, state)?;
    verify(&engine)?;
    // Warm immutable rules-text rendering; characteristic queries still use the
    // complete current-state path, just as an already-open match does.
    black_box(engine.project(PlayerId(1)));
    let mut passes = Vec::with_capacity(config.query_samples);
    profile::begin_transition_counts();
    for _ in 0..config.query_samples {
        let mut sample = engine.clone();
        let started = Instant::now();
        pass(&mut sample)?;
        passes.push(started.elapsed());
        black_box(sample);
    }
    let priority_pass_counters = profile::finish_transition_counts();
    let mut projections = Vec::with_capacity(config.query_samples);
    profile::begin_transition_counts();
    for _ in 0..config.query_samples {
        let started = Instant::now();
        let view = engine.project(PlayerId(1));
        projections.push(started.elapsed());
        if view.battlefield.len() != state.objects().len()
            || ![
                VisibleActionKind::PassPriority,
                VisibleActionKind::ActivateManaAbility,
            ]
            .into_iter()
            .all(|kind| view.actions.iter().any(|action| action.kind == kind))
        {
            return Err(workload_error("guarded projection lost objects or actions"));
        }
        black_box(view);
    }
    let projection_counters = profile::finish_transition_counts();
    for counts in [&priority_pass_counters, &projection_counters] {
        if crate::performance::diagnostic_counts_enabled()
            && (counts.permanent_condition_queries
                != counts.permanent_condition_cache_hits + counts.permanent_condition_cache_misses
                || counts.permanent_condition_reference_checks != 0)
        {
            return Err(workload_error(
                "guarded command/query retained an uncached condition scan",
            ));
        }
    }
    let report = ConditionalCommandReport {
        checked_production_equivalent: true,
        replay_equivalent: true,
        priority_pass: summarize(passes),
        priority_pass_counters,
        projection: summarize(projections),
        projection_counters,
    };
    if config.enforce_budgets
        && (report.priority_pass.p95_ns > 5_000_000
            || report.priority_pass.p99_ns > 20_000_000
            || report.projection.p95_ns > 10_000_000)
    {
        return Err(workload_error(format!(
            "guarded command/query budgets exceeded: {report:?}"
        )));
    }
    Ok(report)
}

fn build_engine(pack: &CardPack, state: &MagicState) -> Result<MagicEngine, PerformanceError> {
    let mut state = state.clone();
    // Restoration replays against the pinned pack.
    state.header.cardpack_hash = pack.canonical_hash();
    state.header.ruleset_hash = pack.ruleset().hash();
    let revision = state.revision;
    let instance = state
        .instances
        .get_mut(state.root_game)
        .expect("fixture game");
    // Match the shared setup state for a kept opening hand. Without this,
    // projection stops at the mulligan offer and skips ordinary legal actions.
    for player in instance.players.values_mut() {
        player.opening_hand.status = OpeningHandStatus::Kept;
    }
    let (_, flow) = instance.flows.iter_mut().next().expect("fixture flow");
    flow.turn.phase = PhaseKind::PrecombatMain;
    flow.turn.step = None;
    flow.priority = PriorityState::Window {
        holder: PlayerId(1),
        started_with: PlayerId(1),
        passed: Vec::new(),
        revision,
    };
    let record = MagicEngineRecord {
        initial_state: state.clone(),
        journal_base_state: None,
        state,
        idempotency: BTreeMap::new(),
        batches: Vec::new(),
        had_committed_batch: false,
        last_priority_grant_cause: crate::PriorityGrantCause::TurnBoundary,
        in_flight: None,
        boundary_work: None,
        work_budget: crate::game::DEFAULT_WORK_BUDGET,
    };
    let mut engine = MagicEngine::from_serialization_record(pack.clone(), record)
        .map_err(|error| workload_error(format!("guarded command fixture: {error}")))?;
    engine.set_execution_mode(ExecutionMode::Production);
    Ok(engine)
}

fn pass(engine: &mut MagicEngine) -> Result<(), PerformanceError> {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    let outcome = engine.submit(meta, MagicCommand::PassPriority);
    if !matches!(outcome, MagicOutcome::Committed(_)) {
        return Err(workload_error(format!(
            "guarded priority pass: {outcome:?}"
        )));
    }
    Ok(())
}

fn verify(engine: &MagicEngine) -> Result<(), PerformanceError> {
    let mut checked = engine.clone();
    checked.set_execution_mode(ExecutionMode::Checked);
    let mut production = engine.clone();
    pass(&mut checked)?;
    pass(&mut production)?;
    if checked.state != production.state
        || checked.batches() != production.batches()
        || [PlayerId(1), PlayerId(2)]
            .into_iter()
            .any(|player| checked.project(player) != production.project(player))
    {
        return Err(workload_error("guarded checked/production mismatch"));
    }
    let replayed = MagicEngine::production_replay_with_pack(
        production.initial_state().clone(),
        production.batches(),
        production.card_pack(),
    )
    .map_err(|error| workload_error(format!("guarded command replay: {error}")))?;
    if replayed != production.state {
        return Err(workload_error("guarded command replay mismatch"));
    }
    Ok(())
}
