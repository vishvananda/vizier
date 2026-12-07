use std::collections::BTreeSet;
use std::hint::black_box;
use std::time::Instant;

use serde::Serialize;
use vizier_content_magic::ProgramId;
use vizier_core::{EventSeq, ObjectId, ValidateDomain};
use vizier_rules::ProposalKind;

use super::p32::{MOUNTAIN, PLAYER, SUPPORTED_CARDPACK, build_engine};
use super::stats::{DurationSummary, summarize};
use super::{PerformanceConfig, PerformanceError, workload_error};
use crate::state::{
    CauseRef, CommittedEvent, Duration, EffectKind, EffectState, EventProvenance, GameInt,
    MagicEventKind, ManaRequirement, ObjectRole, ReplacementClassId, ReplacementEffect, RuleTag,
    RulesSource, Timestamp, VisibilityScope, apply_committed_batch,
    apply_committed_batch_production, ensure_event_proposal_resolved,
    ensure_event_proposal_resolved_checked,
};
use crate::{CardPack, MagicEngine, ManaAbilityActivation};

const SOURCES: usize = 32;
const PAYMENT_AMOUNT: i64 = 3;
const SELECTED_SOURCES: usize = 3;
const EXPIRED_TAP_EFFECTS: usize = 100;
const IRRELEVANT_EFFECTS: usize = 100;

#[derive(Debug, Serialize)]
pub struct PaymentTapReport {
    sources: usize,
    selected_sources: usize,
    expired_tap_effects: usize,
    irrelevant_effects: usize,
    samples: usize,
    checked_production_equivalent: bool,
    transition: DurationSummary,
    counters: crate::state::profile::TransitionCounts,
}

#[cfg(feature = "allocation-profiling")]
#[derive(Debug, Serialize)]
pub struct PaymentTapAllocationReport {
    sources: usize,
    selected_sources: usize,
    live_objects: usize,
    live_effects: usize,
    allocation: super::allocation::AllocationReport,
}

pub(super) fn run(config: &PerformanceConfig) -> Result<PaymentTapReport, PerformanceError> {
    let pack = load_pack()?;
    let (initial, subject) = build_fixture(&pack)?;
    let mut checked = initial.clone();
    let checked_plan = run_payment_tap(&mut checked, subject, true)?;
    verify_result(&checked, &checked_plan, initial.state.revision().0 + 1)?;
    let mut production = initial.clone();
    let production_plan = run_payment_tap(&mut production, subject, false)?;
    verify_result(
        &production,
        &production_plan,
        initial.state.revision().0 + 1,
    )?;
    if checked_plan != production_plan
        || checked.state != production.state
        || checked.state.canonical_hash() != production.state.canonical_hash()
    {
        return Err(workload_error(
            "payment-tap checked and production results do not match",
        ));
    }

    crate::state::profile::begin_transition_counts();
    let mut timings = Vec::with_capacity(config.query_samples);
    for _ in 0..config.query_samples {
        let mut engine = initial.clone();
        let started = Instant::now();
        let plan = run_payment_tap(&mut engine, subject, false)?;
        timings.push(started.elapsed());
        verify_result(&engine, &plan, initial.state.revision().0 + 1)?;
        black_box(engine);
    }
    let counters = crate::state::profile::finish_transition_counts();
    verify_counters(&counters, config.query_samples)?;
    Ok(PaymentTapReport {
        sources: SOURCES,
        selected_sources: SELECTED_SOURCES,
        expired_tap_effects: EXPIRED_TAP_EFFECTS,
        irrelevant_effects: IRRELEVANT_EFFECTS,
        samples: config.query_samples,
        checked_production_equivalent: true,
        transition: summarize(timings),
        counters,
    })
}

#[cfg(feature = "allocation-profiling")]
pub(super) fn measure_allocations(
    enforce_budgets: bool,
) -> Result<PaymentTapAllocationReport, PerformanceError> {
    let pack = load_pack()?;
    let window = super::allocation::AllocationWindow::begin()
        .map_err(|error| workload_error(format!("payment-tap allocation window: {error}")))?;
    let (mut engine, subject) = build_fixture(&pack)?;
    let plan = run_payment_tap(&mut engine, subject, false)?;
    let selected_sources = plan.len();
    drop(plan);
    let live_objects = engine.state.objects().len();
    let live_effects = engine.state.effects().len();
    let retained = window.checkpoint();
    drop(engine);
    let teardown = window.finish();
    let allocation = super::allocation::AllocationReport::from_checkpoints(retained, teardown);
    if allocation.teardown_residue_bytes() != 0 || allocation.preexisting_bytes_released() != 0 {
        return Err(workload_error(format!(
            "payment-tap allocation window is unbalanced: {allocation:?}"
        )));
    }
    if enforce_budgets && allocation.peak_live_bytes() > 4 * 1024 * 1024 {
        return Err(workload_error(format!(
            "payment-tap peak {} bytes exceeds 4 MiB",
            allocation.peak_live_bytes()
        )));
    }
    Ok(PaymentTapAllocationReport {
        sources: SOURCES,
        selected_sources,
        live_objects,
        live_effects,
        allocation,
    })
}

fn load_pack() -> Result<CardPack, PerformanceError> {
    CardPack::from_artifact(SUPPORTED_CARDPACK)
        .map_err(|error| workload_error(format!("payment-tap cardpack: {error}")))
}

fn build_fixture(pack: &CardPack) -> Result<(MagicEngine, ObjectId), PerformanceError> {
    let (mut engine, subject) = build_engine(pack, &vec![MOUNTAIN; SOURCES], 0)?;
    let game = engine.state.root_game;
    for index in 0..(EXPIRED_TAP_EFFECTS + IRRELEVANT_EFFECTS) {
        let tap_effect = index < EXPIRED_TAP_EFFECTS;
        engine
            .state
            .effects_mut()
            .insert_with(|id| EffectState {
                id,
                game,
                flow: None,
                source: RulesSource::Rule(RuleTag(3300)),
                controller: None,
                created_at: Timestamp(1),
                duration: if tap_effect {
                    Duration::UntilEvent(EventSeq(0))
                } else {
                    Duration::Permanent
                },
                program: ProgramId::from_index(0),
                kind: EffectKind::Replacement(ReplacementEffect {
                    proposal_kind: if tap_effect {
                        ProposalKind::TapState
                    } else {
                        ProposalKind::LifeChange
                    },
                    predicate: None,
                    priority: ReplacementClassId(1),
                    remaining: Some(GameInt::new(1)),
                }),
                captured: Vec::new(),
            })
            .map_err(|error| workload_error(format!("payment-tap effect: {error}")))?;
    }
    engine
        .state
        .validate()
        .map_err(|error| workload_error(format!("payment-tap validation: {error}")))?;
    Ok((engine, subject))
}

fn run_payment_tap(
    engine: &mut MagicEngine,
    subject: ObjectId,
    checked: bool,
) -> Result<Vec<ManaAbilityActivation>, PerformanceError> {
    let plan = engine
        .profiling_auto_pay_plan(
            PLAYER,
            subject,
            &[ManaRequirement::Generic(PAYMENT_AMOUNT.into())],
            &[],
        )
        .ok_or_else(|| workload_error("payment-tap plan is missing"))?;
    if plan.len() != SELECTED_SOURCES {
        return Err(workload_error(
            "payment-tap selected the wrong source count",
        ));
    }
    let first_sequence = engine.state.next_event().0;
    let transaction = engine.state.next_transaction;
    let events = plan
        .iter()
        .enumerate()
        .map(|(offset, activation)| {
            let before = engine
                .state
                .objects()
                .get(activation.source)
                .and_then(|object| match &object.role {
                    ObjectRole::Permanent(permanent) => Some(permanent.clone()),
                    _ => None,
                })
                .ok_or_else(|| workload_error("payment-tap source is not a permanent"))?;
            let mut after = before.clone();
            after.tapped = true;
            let kind = MagicEventKind::PermanentChanged {
                object: activation.source,
                before,
                after,
                tapped_by: None,
            };
            let result = if checked {
                ensure_event_proposal_resolved_checked(&engine.state, &kind, &BTreeSet::new())
            } else {
                ensure_event_proposal_resolved(&engine.state, &kind, &BTreeSet::new())
            };
            result.map_err(|error| workload_error(format!("payment-tap proposal: {error}")))?;
            Ok(CommittedEvent {
                sequence: EventSeq(
                    first_sequence + u64::try_from(offset).expect("three payment events fit u64"),
                ),
                provenance: EventProvenance {
                    source: RulesSource::Object(crate::state::ObjectReference::Live(
                        activation.source,
                    )),
                    cause: CauseRef::Rule(RuleTag(3300)),
                    parent: None,
                    transaction,
                },
                visibility: VisibilityScope::Public,
                kind,
            })
        })
        .collect::<Result<Vec<_>, PerformanceError>>()?;
    let result = if checked {
        apply_committed_batch(&mut engine.state, &events)
    } else {
        apply_committed_batch_production(&mut engine.state, &events)
    };
    result.map_err(|error| workload_error(format!("payment-tap reducer: {error}")))?;
    Ok(plan)
}

fn verify_result(
    engine: &MagicEngine,
    plan: &[ManaAbilityActivation],
    expected_revision: u64,
) -> Result<(), PerformanceError> {
    let all_tapped = plan.iter().all(|activation| {
        engine.state.objects().get(activation.source).is_some_and(
            |object| matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.tapped),
        )
    });
    if plan.len() != SELECTED_SOURCES
        || !all_tapped
        || engine.state.revision().0 != expected_revision
    {
        return Err(workload_error("payment-tap produced the wrong state"));
    }
    Ok(())
}

fn verify_counters(
    counters: &crate::state::profile::TransitionCounts,
    samples: usize,
) -> Result<(), PerformanceError> {
    if !super::diagnostic_counts_enabled() {
        return Ok(());
    }
    let tap_queries = samples * SELECTED_SOURCES;
    if counters.payment_searches != samples
        || counters.payment_sources != samples * SOURCES
        || counters.payment_limit_exhaustions != 0
        || counters.proposal_queries != tap_queries
        || counters.proposal_tap_state_queries != tap_queries
        || counters.proposal_full_scan_effects != 0
        || counters.proposal_index_builds != samples
        || counters.proposal_index_effects_scanned
            != samples * (EXPIRED_TAP_EFFECTS + IRRELEVANT_EFFECTS)
        || counters.proposal_index_candidates != tap_queries * EXPIRED_TAP_EFFECTS
        || counters.proposal_candidates != 0
        || counters.proposal_consumed_ids_copied != 0
    {
        return Err(workload_error(format!(
            "payment-tap counters do not describe the workload: {counters:?}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_plans_and_commits_three_indexed_taps() {
        let report = run(&PerformanceConfig {
            query_samples: 1,
            ..PerformanceConfig::default()
        })
        .expect("payment-tap report");
        assert_eq!(report.selected_sources, 3);
        assert_eq!(report.counters.proposal_tap_state_queries, 3);
        assert_eq!(report.counters.proposal_index_candidates, 300);
    }
}
