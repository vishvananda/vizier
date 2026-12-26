use std::collections::BTreeSet;
use std::hint::black_box;
use std::time::Instant;

use serde::Serialize;
use vizier_content_magic::ProgramId;
use vizier_core::{DeterministicRng, EventSeq, MatchId, ObjectId, PlayerId, ValidateDomain};
use vizier_rules::ProposalKind;

use super::stats::{DurationSummary, summarize};
use super::{PerformanceConfig, PerformanceError, workload_error};
use crate::state::{
    DamageEvent, DamagePreventionResult, DamageRecipient, DamageSourceAssignment, Duration,
    EffectId, EffectKind, EffectState, GameInt, MagicEventKind, MagicState, ObjectReference,
    PreventionEffect, ProposalError, ProposalInterceptionKind, ReplacementClassId,
    ReplacementEffect, RuleTag, RulesSource, Timestamp, ensure_event_proposal_resolved,
    ensure_event_proposal_resolved_checked,
};

const EFFECTS: usize = 200;
const PROPOSALS_PER_SAMPLE: usize = 100;
const ACTIVE_EFFECT_COUNTS: [usize; 2] = [0, 100];
const PLAYER: PlayerId = PlayerId(1);

#[derive(Debug, Serialize)]
pub struct AdversarialProposalReport {
    effects: usize,
    active_effects: usize,
    consumed_effects: usize,
    proposals_per_sample: usize,
    samples: usize,
    transition: DurationSummary,
    counters: crate::state::profile::TransitionCounts,
}

#[cfg(feature = "allocation-profiling")]
#[derive(Debug, Serialize)]
pub struct AdversarialProposalAllocationReport {
    effects: usize,
    active_effects: usize,
    consumed_effects: usize,
    proposals: usize,
    live_effects: usize,
    allocation: super::allocation::AllocationReport,
}

pub(super) fn run(
    config: &PerformanceConfig,
) -> Result<Vec<AdversarialProposalReport>, PerformanceError> {
    ACTIVE_EFFECT_COUNTS
        .into_iter()
        .map(|active_effects| run_variant(active_effects, config.query_samples))
        .collect()
}

fn run_variant(
    active_effects: usize,
    samples: usize,
) -> Result<AdversarialProposalReport, PerformanceError> {
    let fixture = build_fixture(active_effects)?;
    verify_fixture(&fixture)?;

    crate::state::profile::begin_transition_counts();
    let mut timings = Vec::with_capacity(samples);
    for _ in 0..samples {
        let mut state = fixture.state.clone();
        // Verification warmed the fixture. A clone now shares that index;
        // each measured sample must still include one cold proposal scan.
        state.invalidate_proposal_effect_index();
        let started = Instant::now();
        run_proposals(&state, &fixture.event, &fixture.consumed)?;
        timings.push(started.elapsed());
        black_box(state);
    }
    let counters = crate::state::profile::finish_transition_counts();
    verify_counters(&counters, active_effects, samples)?;
    Ok(AdversarialProposalReport {
        effects: EFFECTS,
        active_effects,
        consumed_effects: active_effects,
        proposals_per_sample: PROPOSALS_PER_SAMPLE,
        samples,
        transition: summarize(timings),
        counters,
    })
}

#[cfg(feature = "allocation-profiling")]
pub(super) fn measure_allocations(
    enforce_budgets: bool,
) -> Result<Vec<AdversarialProposalAllocationReport>, PerformanceError> {
    ACTIVE_EFFECT_COUNTS
        .into_iter()
        .map(|active_effects| measure_variant_allocations(active_effects, enforce_budgets))
        .collect()
}

#[cfg(feature = "allocation-profiling")]
fn measure_variant_allocations(
    active_effects: usize,
    enforce_budgets: bool,
) -> Result<AdversarialProposalAllocationReport, PerformanceError> {
    let window = super::allocation::AllocationWindow::begin()
        .map_err(|error| workload_error(format!("X allocation window: {error}")))?;
    let fixture = build_fixture(active_effects)?;
    run_proposals(&fixture.state, &fixture.event, &fixture.consumed)?;
    let live_effects = fixture.state.effects().len();
    let retained = window.checkpoint();
    drop(fixture);
    let teardown = window.finish();
    let allocation = super::allocation::AllocationReport::from_checkpoints(retained, teardown);
    if allocation.teardown_residue_bytes() != 0 || allocation.preexisting_bytes_released() != 0 {
        return Err(workload_error(format!(
            "X {active_effects}-active allocation window is unbalanced: {allocation:?}"
        )));
    }
    if enforce_budgets && allocation.peak_live_bytes() > 4 * 1024 * 1024 {
        return Err(workload_error(format!(
            "X {active_effects}-active peak {} bytes exceeds 4 MiB",
            allocation.peak_live_bytes()
        )));
    }
    Ok(AdversarialProposalAllocationReport {
        effects: EFFECTS,
        active_effects,
        consumed_effects: active_effects,
        proposals: PROPOSALS_PER_SAMPLE,
        live_effects,
        allocation,
    })
}

struct ProposalFixture {
    state: MagicState,
    event: MagicEventKind,
    consumed: BTreeSet<EffectId>,
    active: Vec<EffectId>,
}

fn build_fixture(active_effects: usize) -> Result<ProposalFixture, PerformanceError> {
    let match_id = MatchId(*b"runtime-x-------");
    let rng = DeterministicRng::new(match_id, [73; 32], 0).snapshot();
    let mut state = MagicState::new_two_player(match_id, [PLAYER, PlayerId(2)], rng)
        .map_err(|error| workload_error(format!("X state: {error}")))?;
    let game = state.root_game;
    let mut active = Vec::with_capacity(active_effects);
    let mut active_prevention = Vec::with_capacity(active_effects / 2);
    for index in 0..EFFECTS {
        let is_active = index < active_effects;
        let is_prevention = index % 2 == 1;
        let id = state
            .effects_mut()
            .insert_with(|id| EffectState {
                id,
                game,
                flow: None,
                source: RulesSource::Rule(RuleTag(3200)),
                controller: None,
                created_at: Timestamp(1),
                duration: if is_active {
                    Duration::Permanent
                } else {
                    Duration::UntilEvent(EventSeq(0))
                },
                program: ProgramId::from_index(0),
                kind: if is_prevention {
                    EffectKind::Prevention(PreventionEffect {
                        proposal_kind: ProposalKind::Damage,
                        predicate: None,
                        priority: ReplacementClassId(
                            u32::try_from(index % 4).expect("four priorities fit u32"),
                        ),
                        shield: GameInt::new(1),
                    })
                } else {
                    EffectKind::Replacement(ReplacementEffect {
                        proposal_kind: ProposalKind::Damage,
                        predicate: None,
                        priority: ReplacementClassId(
                            u32::try_from(index % 4).expect("four priorities fit u32"),
                        ),
                        remaining: Some(GameInt::new(1)),
                    })
                },
                captured: Vec::new(),
            })
            .map_err(|error| workload_error(format!("X effect: {error}")))?;
        if is_active {
            active.push(id);
            if is_prevention {
                active_prevention.push(id);
            }
        }
    }
    state
        .validate()
        .map_err(|error| workload_error(format!("X validation: {error}")))?;

    let recorded_prevention = active_prevention.into_iter().take(10).collect::<Vec<_>>();
    let recorded = recorded_prevention.iter().copied().collect::<BTreeSet<_>>();
    let consumed = active
        .iter()
        .copied()
        .filter(|effect| !recorded.contains(effect))
        .collect::<BTreeSet<_>>();
    let event = damage_event(
        game,
        recorded_prevention
            .into_iter()
            .map(|effect| DamagePreventionResult {
                effect,
                prevented: GameInt::new(1),
                shield_before: GameInt::new(1),
                shield_after: GameInt::ZERO,
            })
            .collect(),
    );
    Ok(ProposalFixture {
        state,
        event,
        consumed,
        active,
    })
}

fn damage_event(
    game: crate::state::GameInstanceId,
    prevention: Vec<DamagePreventionResult>,
) -> MagicEventKind {
    MagicEventKind::DamageDealt(DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(ObjectId::from_parts(0, 1)),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game,
                player: PLAYER,
                amount: GameInt::new(1),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: prevention
            .into_iter()
            .map(crate::state::DamagePrevention::Shield)
            .collect(),
    })
}

fn verify_fixture(fixture: &ProposalFixture) -> Result<(), PerformanceError> {
    let game = fixture.state.root_game;
    let unconsumed = damage_event(game, Vec::new());
    if fixture.active.is_empty() {
        ensure_event_proposal_resolved(&fixture.state, &unconsumed, &BTreeSet::new())
            .map_err(|error| workload_error(format!("X expired production check: {error}")))?;
        ensure_event_proposal_resolved_checked(&fixture.state, &unconsumed, &BTreeSet::new())
            .map_err(|error| workload_error(format!("X expired checked check: {error}")))?;
    } else {
        let error = ensure_event_proposal_resolved(&fixture.state, &unconsumed, &BTreeSet::new())
            .expect_err("active X effects must intercept");
        verify_unhandled(&error, fixture.active.len())?;
        let checked =
            ensure_event_proposal_resolved_checked(&fixture.state, &unconsumed, &BTreeSet::new())
                .expect_err("checked active X effects must intercept");
        verify_unhandled(&checked, fixture.active.len())?;
    }
    ensure_event_proposal_resolved(&fixture.state, &fixture.event, &fixture.consumed)
        .map_err(|error| workload_error(format!("X consumed check: {error}")))
}

fn verify_unhandled(error: &ProposalError, expected: usize) -> Result<(), PerformanceError> {
    let ProposalError::Unhandled { effects, .. } = error else {
        return Err(workload_error("X checked proposal index mismatch"));
    };
    let replacements = effects
        .iter()
        .filter(|effect| effect.kind == ProposalInterceptionKind::Replacement)
        .count();
    let preventions = effects.len().saturating_sub(replacements);
    if effects.len() != expected
        || replacements != expected / 2
        || preventions != expected / 2
        || !effects
            .windows(2)
            .all(|pair| (pair[0].priority, pair[0].effect) <= (pair[1].priority, pair[1].effect))
    {
        return Err(workload_error(
            "X interception order or kind count is wrong",
        ));
    }
    Ok(())
}

fn run_proposals(
    state: &MagicState,
    event: &MagicEventKind,
    consumed: &BTreeSet<EffectId>,
) -> Result<(), PerformanceError> {
    for _ in 0..PROPOSALS_PER_SAMPLE {
        ensure_event_proposal_resolved(state, event, consumed)
            .map_err(|error| workload_error(format!("X proposal: {error}")))?;
    }
    Ok(())
}

fn verify_counters(
    counters: &crate::state::profile::TransitionCounts,
    active_effects: usize,
    samples: usize,
) -> Result<(), PerformanceError> {
    if !super::diagnostic_counts_enabled() {
        return Ok(());
    }
    let queries = samples * PROPOSALS_PER_SAMPLE;
    if counters.proposal_queries != queries
        || counters.proposal_full_scan_effects != 0
        || counters.proposal_index_builds != samples
        || counters.proposal_index_effects_scanned != samples * EFFECTS
        || counters.proposal_index_candidates != queries * EFFECTS
        || counters.proposal_candidates != 0
        || counters.proposal_consumed_membership_checks != queries * EFFECTS
        || counters.proposal_consumed_ids_copied != queries * active_effects
    {
        return Err(workload_error(format!(
            "X counters do not describe the workload: {counters:?}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_checks_order_and_consumed_membership_without_full_scans() {
        let reports = run(&PerformanceConfig {
            query_samples: 1,
            ..PerformanceConfig::default()
        })
        .expect("X reports");
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[1].counters.proposal_index_candidates, 20_000);
        assert_eq!(reports[1].counters.proposal_consumed_ids_copied, 10_000);
        assert_eq!(reports[1].counters.proposal_full_scan_effects, 0);
    }
}
