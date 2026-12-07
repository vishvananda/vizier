use std::hint::black_box;
use std::time::{Duration, Instant};

use vizier_core::{ActorId, CheckedI64, ClientCommandId, PlayerId};

use super::{PerformanceError, workload_error};
use crate::state::{
    CauseRef, CommittedBatch, CommittedEvent, CommittedResult, EventProvenance, MagicEventKind,
    MagicState, RuleTag, RulesSource, VisibilityScope, apply_committed_batch_production,
};
use crate::{CommandOrigin, MagicEngine};

#[cfg(not(test))]
pub(super) const LONG_REPLAY_EVENTS: usize = 10_000;
#[cfg(test)]
pub(super) const LONG_REPLAY_EVENTS: usize = 10;

pub(super) struct ReplayWorkload {
    initial: MagicState,
    batches: Vec<CommittedBatch>,
    incremental_roots: Vec<vizier_core::Hash256>,
    final_state: MagicState,
}

pub(super) fn build(
    initial: &MagicState,
    player: PlayerId,
    event_count: usize,
) -> Result<ReplayWorkload, PerformanceError> {
    let mut state = initial.clone();
    let starting_life = state
        .instances
        .get(state.root_game)
        .and_then(|game| game.players.get(&player))
        .map(|player| player.life)
        .ok_or_else(|| workload_error("long-replay player is missing"))?;
    let alternate_life = starting_life
        .checked_sub(CheckedI64::new(1))
        .map_err(|_| workload_error("long-replay life total cannot decrement"))?;
    let mut batches = Vec::with_capacity(event_count);
    let mut incremental = crate::state::IncrementalStateHash::from_state(&state);
    let mut incremental_roots = Vec::with_capacity(event_count);
    for index in 0..event_count {
        let command = ClientCommandId(
            u64::try_from(index + 1).map_err(|_| workload_error("replay command overflow"))?,
        );
        let (before, after) = if index.is_multiple_of(2) {
            (starting_life, alternate_life)
        } else {
            (alternate_life, starting_life)
        };
        let base_revision = state.revision();
        let first_event = state.next_event();
        let event = CommittedEvent {
            sequence: first_event,
            provenance: EventProvenance {
                source: RulesSource::Rule(RuleTag(1)),
                cause: CauseRef::Command(command),
                parent: None,
                transaction: state.next_transaction,
            },
            visibility: VisibilityScope::Public,
            kind: MagicEventKind::LifeChanged {
                game: state.root_game,
                player,
                before,
                after,
            },
        };
        apply_committed_batch_production(&mut state, std::slice::from_ref(&event))
            .map_err(|error| workload_error(format!("build long replay: {error}")))?;
        incremental.refresh_after_batch(&state, std::slice::from_ref(&event));
        let rebuilt = crate::state::IncrementalStateHash::from_state(&state);
        if incremental.root() != rebuilt.root() {
            return Err(workload_error(
                "incremental replay root differs from complete reconstruction",
            ));
        }
        incremental_roots.push(incremental.root());
        batches.push(CommittedBatch {
            command,
            actor: ActorId(u64::from(player.0)),
            origin: CommandOrigin::Player,
            base_revision,
            revision: state.revision(),
            first_event,
            events: vec![event],
            result: CommittedResult::Applied,
            event_chain_hash: state.event_chain_hash(),
            state_hash: state.canonical_hash(),
        });
    }
    Ok(ReplayWorkload {
        initial: initial.clone(),
        batches,
        incremental_roots,
        final_state: state,
    })
}

pub(super) fn incremental_samples(
    workload: &ReplayWorkload,
    count: usize,
) -> Result<Vec<Duration>, PerformanceError> {
    (0..count)
        .map(|_| {
            let mut state = workload.initial.clone();
            let mut incremental = crate::state::IncrementalStateHash::from_state(&state);
            let started = Instant::now();
            for (batch, expected_root) in workload.batches.iter().zip(&workload.incremental_roots) {
                apply_committed_batch_production(&mut state, &batch.events)
                    .map_err(|error| workload_error(format!("incremental replay: {error}")))?;
                incremental.refresh_after_batch(&state, &batch.events);
                if incremental.root() != *expected_root {
                    return Err(workload_error("incremental replay root diverged"));
                }
            }
            let elapsed = started.elapsed();
            if state != workload.final_state {
                return Err(workload_error("incremental replay state diverged"));
            }
            black_box(incremental.root());
            Ok(elapsed)
        })
        .collect()
}

pub(super) fn reducer_only_samples(
    workload: &ReplayWorkload,
    count: usize,
) -> Result<Vec<Duration>, PerformanceError> {
    (0..count)
        .map(|_| {
            let mut state = workload.initial.clone();
            let started = Instant::now();
            for batch in &workload.batches {
                apply_committed_batch_production(&mut state, &batch.events)
                    .map_err(|error| workload_error(format!("reducer-only replay: {error}")))?;
            }
            let elapsed = started.elapsed();
            if state != workload.final_state {
                return Err(workload_error("reducer-only replay state diverged"));
            }
            black_box(state.event_chain_hash());
            Ok(elapsed)
        })
        .collect()
}

pub(super) fn samples(
    workload: &ReplayWorkload,
    count: usize,
) -> Result<Vec<Duration>, PerformanceError> {
    (0..count)
        .map(|_| {
            let initial = workload.initial.clone();
            let started = Instant::now();
            let replayed = MagicEngine::production_replay(initial, &workload.batches)
                .map_err(|error| workload_error(format!("long replay: {error}")))?;
            let elapsed = started.elapsed();
            if replayed != workload.final_state {
                return Err(workload_error("long replay state diverged"));
            }
            black_box(replayed.event_chain_hash());
            Ok(elapsed)
        })
        .collect()
}

pub(super) fn events_per_second(event_count: usize, p50_ns: u128) -> Result<f64, PerformanceError> {
    let event_count = u32::try_from(event_count)
        .map_err(|_| workload_error("long-replay event count does not fit u32"))?;
    let p50_ns = u64::try_from(p50_ns)
        .map_err(|_| workload_error("long-replay p50 does not fit u64 nanoseconds"))?;
    Ok(f64::from(event_count) / Duration::from_nanos(p50_ns).as_secs_f64())
}
