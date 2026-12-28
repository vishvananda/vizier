use std::collections::BTreeSet;
use std::hint::black_box;
use std::time::Instant;

use serde::Serialize;
use vizier_content_magic::ProgramId;
use vizier_core::{EventSeq, MatchId, PlayerId, ValidateDomain};
use vizier_rules::ProposalKind;

use super::fixture;
use super::stats::{DurationSummary, summarize};
use super::{PerformanceConfig, PerformanceError};
use crate::CardPack;
use crate::state::{
    CauseRef, CommittedEvent, Duration, EffectKind, EffectState, EventProvenance, GameInt,
    MagicEventKind, MagicState, ObjectRole, ReplacementClassId, ReplacementEffect, RuleTag,
    RulesSource, Timestamp, VisibilityScope, apply_committed_batch,
    apply_committed_batch_production, ensure_event_proposal_resolved,
    ensure_event_proposal_resolved_checked,
};

const CARDPACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cardpacks/vertical-slice.vzc"
));
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAYER: PlayerId = PlayerId(1);
const PERMANENTS: usize = 100;
const EFFECT_COUNTS: [usize; 3] = [0, 40, 200];

#[derive(Debug, Serialize)]
pub struct MassUntapReport {
    permanents: usize,
    irrelevant_effects: usize,
    samples: usize,
    checked_production_equivalent: bool,
    transition: DurationSummary,
    counters: crate::state::profile::TransitionCounts,
}

#[cfg(feature = "allocation-profiling")]
#[derive(Debug, Serialize)]
pub struct MassUntapAllocationReport {
    permanents: usize,
    irrelevant_effects: usize,
    live_objects: usize,
    live_effects: usize,
    allocation: super::allocation::AllocationReport,
}

pub(super) fn run(config: &PerformanceConfig) -> Result<Vec<MassUntapReport>, PerformanceError> {
    let pack = CardPack::from_artifact(CARDPACK)
        .map_err(|error| workload_error(format!("U100 cardpack: {error}")))?;
    EFFECT_COUNTS
        .into_iter()
        .map(|effect_count| run_variant(&pack, effect_count, config.query_samples))
        .collect()
}

#[cfg(feature = "allocation-profiling")]
pub(super) fn measure_allocations(
    enforce_budgets: bool,
) -> Result<Vec<MassUntapAllocationReport>, PerformanceError> {
    let pack = CardPack::from_artifact(CARDPACK)
        .map_err(|error| workload_error(format!("U100 cardpack: {error}")))?;
    EFFECT_COUNTS
        .into_iter()
        .map(|effect_count| measure_variant_allocations(&pack, effect_count, enforce_budgets))
        .collect()
}

#[cfg(feature = "allocation-profiling")]
fn measure_variant_allocations(
    pack: &CardPack,
    effect_count: usize,
    enforce_budgets: bool,
) -> Result<MassUntapAllocationReport, PerformanceError> {
    let window = super::allocation::AllocationWindow::begin()
        .map_err(|error| workload_error(format!("U100 allocation window: {error}")))?;
    let mut state = build_state(pack, effect_count)?;
    run_mass_untap(&mut state, false)?;
    let live_objects = state.objects().len();
    let live_effects = state.effects().len();
    let retained = window.checkpoint();
    drop(state);
    let teardown = window.finish();
    let allocation = super::allocation::AllocationReport::from_checkpoints(retained, teardown);
    if allocation.teardown_residue_bytes() != 0 || allocation.preexisting_bytes_released() != 0 {
        return Err(workload_error(format!(
            "U100 {effect_count}-effect allocation window is unbalanced: {allocation:?}"
        )));
    }
    if enforce_budgets && allocation.peak_live_bytes() > 4 * 1024 * 1024 {
        return Err(workload_error(format!(
            "U100 {effect_count}-effect peak {} bytes exceeds 4 MiB",
            allocation.peak_live_bytes()
        )));
    }
    Ok(MassUntapAllocationReport {
        permanents: PERMANENTS,
        irrelevant_effects: effect_count,
        live_objects,
        live_effects,
        allocation,
    })
}

fn run_variant(
    pack: &CardPack,
    effect_count: usize,
    samples: usize,
) -> Result<MassUntapReport, PerformanceError> {
    let initial = build_state(pack, effect_count)?;
    let expected_revision = initial.revision().0 + 1;
    let mut checked = initial.clone();
    run_mass_untap(&mut checked, true)?;
    verify_result(&checked, expected_revision)?;
    let mut production = initial.clone();
    run_mass_untap(&mut production, false)?;
    verify_result(&production, expected_revision)?;
    if checked != production || checked.canonical_hash() != production.canonical_hash() {
        return Err(workload_error(
            "U100 checked and production states do not match",
        ));
    }

    crate::state::profile::begin_transition_counts();
    let mut timings = Vec::with_capacity(samples);
    for _ in 0..samples {
        let mut state = initial.clone();
        let started = Instant::now();
        run_mass_untap(&mut state, false)?;
        let elapsed = started.elapsed();
        verify_result(&state, expected_revision)?;
        black_box(state);
        timings.push(elapsed);
    }
    let counters = crate::state::profile::finish_transition_counts();
    // Without effects, production skips both the index and the lookup.
    let expected_builds = if effect_count == 0 { 0 } else { samples };
    let expected_queries = expected_builds * PERMANENTS;
    if super::diagnostic_counts_enabled()
        && (counters.proposal_tap_state_queries != expected_queries
            || counters.proposal_full_scan_effects != 0
            || counters.proposal_index_builds != expected_builds
            || counters.proposal_index_effects_scanned != samples * effect_count
            || counters.proposal_index_candidates != 0)
    {
        return Err(workload_error(format!(
            "U100 counters do not describe the workload: {counters:?}"
        )));
    }
    Ok(MassUntapReport {
        permanents: PERMANENTS,
        irrelevant_effects: effect_count,
        samples,
        checked_production_equivalent: true,
        transition: summarize(timings),
        counters,
    })
}

fn build_state(pack: &CardPack, effect_count: usize) -> Result<MagicState, PerformanceError> {
    let fixture = fixture::two_player_permanents(
        pack,
        BEARS,
        MatchId(*b"runtime-u100----"),
        31,
        PERMANENTS,
        PLAYER,
        true,
    )?;
    let mut state = fixture.state;
    let game = state.root_game;
    for _ in 0..effect_count {
        state
            .effects_mut()
            .insert_with(|id| EffectState {
                id,
                game,
                flow: None,
                source: RulesSource::Rule(RuleTag(3100)),
                controller: None,
                created_at: Timestamp(1),
                duration: Duration::Permanent,
                program: ProgramId::from_index(0),
                kind: EffectKind::Replacement(ReplacementEffect {
                    proposal_kind: ProposalKind::LifeChange,
                    predicate: None,
                    priority: ReplacementClassId(1),
                    remaining: Some(GameInt::new(1)),
                }),
                captured: Vec::new(),
            })
            .map_err(|error| workload_error(format!("U100 effect: {error}")))?;
    }
    state
        .validate()
        .map_err(|error| workload_error(format!("U100 validation: {error}")))?;
    Ok(state)
}

fn run_mass_untap(state: &mut MagicState, checked: bool) -> Result<(), PerformanceError> {
    let consumed = BTreeSet::new();
    let first_sequence = state.next_event().0;
    let transaction = state.next_transaction;
    let objects = state.objects().iter().map(|(id, _)| id).collect::<Vec<_>>();
    let events = objects
        .into_iter()
        .enumerate()
        .map(|(offset, object)| {
            let kind = MagicEventKind::PermanentChanged {
                object,
                before: fixture::permanent(PLAYER, true),
                after: fixture::permanent(PLAYER, false),
                tapped_by: None,
            };
            let result = if checked {
                ensure_event_proposal_resolved_checked(state, &kind, &consumed)
            } else {
                ensure_event_proposal_resolved(state, &kind, &consumed)
            };
            result.map_err(|error| workload_error(format!("U100 proposal: {error}")))?;
            Ok(CommittedEvent {
                sequence: EventSeq(
                    first_sequence + u64::try_from(offset).expect("100 event offsets fit u64"),
                ),
                provenance: EventProvenance {
                    source: RulesSource::Rule(RuleTag(3100)),
                    cause: CauseRef::Rule(RuleTag(3100)),
                    parent: None,
                    transaction,
                },
                visibility: VisibilityScope::Public,
                kind,
            })
        })
        .collect::<Result<Vec<_>, PerformanceError>>()?;
    let result = if checked {
        apply_committed_batch(state, &events)
    } else {
        apply_committed_batch_production(state, &events)
    };
    result.map_err(|error| workload_error(format!("U100 reducer: {error}")))
}

fn verify_result(state: &MagicState, expected_revision: u64) -> Result<(), PerformanceError> {
    if state.revision().0 != expected_revision
        || state.objects().iter().any(|(_, object)| {
            !matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.tapped)
        })
    {
        return Err(workload_error("U100 mass untap produced the wrong state"));
    }
    Ok(())
}

fn workload_error(error: impl Into<String>) -> PerformanceError {
    PerformanceError::Workload(error.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_exposes_zero_candidates_for_irrelevant_effects() {
        let reports = run(&PerformanceConfig {
            query_samples: 1,
            ..PerformanceConfig::default()
        })
        .expect("U100 reports");
        assert_eq!(reports.len(), 3);
        let empty = &reports[0].counters;
        assert_eq!(empty.proposal_queries, 0);
        assert_eq!(empty.proposal_index_builds, 0);
        assert_eq!(empty.proposal_index_effects_scanned, 0);
        for (report, effects) in [(&reports[1], 40), (&reports[2], 200)] {
            let counts = &report.counters;
            assert_eq!(counts.proposal_queries, PERMANENTS);
            assert_eq!(counts.proposal_index_builds, 1);
            assert_eq!(counts.proposal_full_scan_effects, 0);
            assert_eq!(counts.proposal_index_effects_scanned, effects);
            assert_eq!(counts.proposal_index_candidates, 0);
        }
    }
}
