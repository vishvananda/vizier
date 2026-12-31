//! Combat membership, captured-object restrictions, and temporary-absence facts.

use std::{collections::BTreeSet, hint::black_box, time::Instant};

use serde::Serialize;
use vizier_core::{EventSeq, ObjectId, PlayerId, ValidateDomain};

use super::{
    PerformanceConfig, PerformanceError,
    stats::{DurationSummary, summarize},
    workload_error,
};
use crate::state::{
    AttackOrigin, AttackerAssignment, BlockOrigin, BlockStatus, BlockerAssignment, CauseRef,
    CombatId, CombatStage, CombatState, CommittedEvent, DefenderRef, Duration, EffectKind,
    EffectState, EventProvenance, MagicEventKind, MagicState, ObjectReference, ObjectRole,
    PhaseKind, RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, StepKind, TypedValue,
    VisibilityScope, apply_committed_batch, apply_committed_batch_production,
};
use crate::{CardPack, MagicEngine};

#[cfg(feature = "allocation-profiling")]
use super::fixture;

const PAIRS: usize = 32;
const EFFECTS: usize = 256;
const CREATURE: &str = "60ba93eb-39e6-4af2-9c66-cd38f72daff2";

#[derive(Debug, Serialize)]
pub struct CombatReport {
    combatants: usize,
    effects: usize,
    samples: usize,
    blocker_query: DurationSummary,
    membership_reconciliation: DurationSummary,
    phase_out: DurationSummary,
    checked_production_equivalent: bool,
    counters: crate::state::profile::TransitionCounts,
}

#[cfg(feature = "allocation-profiling")]
#[derive(Debug, Serialize)]
pub struct CombatAllocationReport {
    #[serde(flatten)]
    live: fixture::LiveArenaCounts,
    retained_information_snapshots: usize,
    allocation: super::allocation::AllocationReport,
}

struct Fixture {
    engine: MagicEngine,
    blockers: Vec<ObjectId>,
}

pub(super) fn run(config: &PerformanceConfig) -> Result<CombatReport, PerformanceError> {
    let pack = load_pack()?;
    let fixture = build_fixture(&pack)?;
    let mut checked = fixture.engine.clone();
    let mut production = fixture.engine.clone();
    phase_out(&mut checked, &fixture.blockers, true)?;
    phase_out(&mut production, &fixture.blockers, false)?;
    if checked.state != production.state {
        return Err(workload_error("combat phasing reducer mismatch"));
    }
    let mut checked = fixture.engine.clone();
    let mut production = fixture.engine.clone();
    change_controllers(&mut checked, &fixture.blockers)?;
    change_controllers(&mut production, &fixture.blockers)?;
    reconcile_membership(&mut checked, true)?;
    reconcile_membership(&mut production, false)?;
    if checked.state != production.state {
        return Err(workload_error("combat membership reducer mismatch"));
    }
    let mut queries = Vec::new();
    let mut membership = Vec::new();
    let mut phasing = Vec::new();
    crate::state::profile::begin_transition_counts();
    for _ in 0..config.query_samples {
        let started = Instant::now();
        query_blockers(&fixture)?;
        queries.push(started.elapsed());
        let mut engine = fixture.engine.clone();
        change_controllers(&mut engine, &fixture.blockers)?;
        let started = Instant::now();
        reconcile_membership(&mut engine, false)?;
        membership.push(started.elapsed());
        if !current_combat(&engine.state)?.blockers.is_empty() {
            return Err(workload_error("changed-control blockers remain in combat"));
        }
        let mut engine = fixture.engine.clone();
        let started = Instant::now();
        phase_out(&mut engine, &fixture.blockers, false)?;
        phasing.push(started.elapsed());
        black_box(engine);
    }
    let counters = crate::state::profile::finish_transition_counts();
    #[cfg(any(test, feature = "runtime-profiling"))]
    if counters.combat_membership_candidates != config.query_samples * PAIRS * 2
        || counters.combat_membership_removals != config.query_samples * PAIRS
    {
        return Err(workload_error(
            "combat membership did not inspect exactly its combatants",
        ));
    }
    let report = CombatReport {
        combatants: PAIRS * 2,
        effects: EFFECTS,
        samples: config.query_samples,
        blocker_query: summarize(queries),
        membership_reconciliation: summarize(membership),
        phase_out: summarize(phasing),
        checked_production_equivalent: true,
        counters,
    };
    if config.enforce_budgets
        && (report.blocker_query.p95_ns > 10_000_000
            || report.membership_reconciliation.p95_ns > 5_000_000
            || report.phase_out.p95_ns > 20_000_000)
    {
        return Err(workload_error(format!(
            "combat workload exceeded query/transition budgets: {report:?}"
        )));
    }
    Ok(report)
}

fn load_pack() -> Result<CardPack, PerformanceError> {
    CardPack::supported_playtest().map_err(|error| workload_error(error.to_string()))
}

fn reconcile_membership(engine: &mut MagicEngine, checked: bool) -> Result<(), PerformanceError> {
    let events = crate::game::combat_membership::mutations(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        &[engine.state.root_game],
    )
    .map_err(|error| workload_error(error.to_string()))?;
    apply(&mut engine.state, events, checked)
}

fn build_fixture(pack: &CardPack) -> Result<Fixture, PerformanceError> {
    let (mut engine, _) = super::p32::build_engine(pack, &vec![CREATURE; PAIRS * 2], 0)?;
    let game = engine.state.root_game;
    let objects = engine
        .state
        .objects()
        .iter()
        .filter_map(|(id, object)| matches!(object.role, ObjectRole::Permanent(_)).then_some(id))
        .collect::<Vec<_>>();
    let (attackers, blockers) = objects.split_at(PAIRS);
    let flow = engine
        .state
        .instances
        .get(game)
        .unwrap()
        .flows
        .iter()
        .next()
        .unwrap()
        .0;
    engine.state.next_event = EventSeq(10);
    for object in blockers {
        let ObjectRole::Permanent(permanent) =
            &mut engine.state.objects_mut().get_mut(*object).unwrap().role
        else {
            unreachable!();
        };
        permanent.base_controller = PlayerId(2);
    }
    let current = engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .flows
        .get_mut(flow)
        .unwrap();
    current.turn.phase = PhaseKind::Combat;
    current.turn.step = Some(StepKind::DeclareBlockers);
    current.combat = Some(
        CombatState {
            id: CombatId(1),
            phase_owner: PlayerId(1),
            attacking_players: vec![PlayerId(1)],
            defending_players: vec![PlayerId(2)],
            player_attacks: std::collections::BTreeSet::new(),
            declared_defenders: std::collections::BTreeSet::new(),
            had_attackers: true,
            stage: CombatStage::BlockersDeclared,
            damage_step: None,
            attackers: attackers
                .iter()
                .zip(blockers)
                .map(|(attacker, blocker)| AttackerAssignment {
                    attacker: *attacker,
                    controller: PlayerId(1),
                    origin: AttackOrigin::PutAttacking,
                    declared_defender: DefenderRef::Player(PlayerId(2)),
                    current_defender: Some(DefenderRef::Player(PlayerId(2))),
                    defending_player: PlayerId(2),
                    declared_at: EventSeq(7),
                    block_status: BlockStatus::BecameBlocked { event: EventSeq(8) },
                    band: None,
                    blockers_seen: BTreeSet::from([ObjectReference::Live(*blocker)]),
                })
                .collect(),
            blockers: blockers
                .iter()
                .zip(attackers)
                .map(|(blocker, attacker)| BlockerAssignment {
                    blocker: *blocker,
                    controller: PlayerId(2),
                    attackers: vec![*attacker],
                    origin: BlockOrigin::EffectMadeBlocking,
                    declared_at: EventSeq(8),
                })
                .collect(),
        }
        .into(),
    );
    let created_at = engine.state.next_timestamp;
    for index in 0..EFFECTS {
        engine
            .state
            .effects_mut()
            .insert_with(|id| EffectState {
                id,
                game,
                flow: Some(flow),
                source: RulesSource::Rule(RuleTag(506_004)),
                controller: None,
                created_at,
                duration: Duration::Permanent,
                program: vizier_content_magic::ProgramId::from_index(0),
                kind: EffectKind::Query(RuleQueryEffect {
                    kind: RuleQueryKind::Restriction,
                    query: RuleTag(if index + 1 == EFFECTS { 54 } else { 41 }),
                    predicate: None,
                    priority: 0,
                }),
                captured: vec![TypedValue::Object(ObjectReference::Live(blockers[0]))],
            })
            .map_err(|error| workload_error(error.to_string()))?;
    }
    engine.state.invalidate_characteristic_effect_index();
    engine
        .state
        .validate()
        .map_err(|error| workload_error(error.to_string()))?;
    Ok(Fixture {
        engine,
        blockers: blockers.to_vec(),
    })
}

fn current_combat(state: &MagicState) -> Result<&CombatState, PerformanceError> {
    state
        .instances
        .get(state.root_game)
        .and_then(|game| game.flows.iter().next())
        .and_then(|(_, flow)| flow.combat.as_deref())
        .ok_or_else(|| workload_error("combat fixture has no combat"))
}

fn query_blockers(fixture: &Fixture) -> Result<(), PerformanceError> {
    let legal = fixture
        .blockers
        .iter()
        .filter(|id| black_box(fixture.engine.can_block(**id, PlayerId(2))))
        .count();
    if legal != PAIRS - 1 {
        return Err(workload_error(
            "combat fixture did not exercise blocking prohibition",
        ));
    }
    Ok(())
}

fn change_controllers(
    engine: &mut MagicEngine,
    blockers: &[ObjectId],
) -> Result<(), PerformanceError> {
    let events = blockers
        .iter()
        .map(|object| {
            let ObjectRole::Permanent(before) = &engine.state.objects().get(*object).unwrap().role
            else {
                unreachable!();
            };
            let mut after = before.clone();
            after.base_controller = PlayerId(1);
            MagicEventKind::PermanentChanged {
                object: *object,
                before: before.clone(),
                after,
                tapped_by: None,
            }
        })
        .collect();
    apply(&mut engine.state, events, false)
}

fn phase_out(
    engine: &mut MagicEngine,
    blockers: &[ObjectId],
    checked: bool,
) -> Result<(), PerformanceError> {
    let events = crate::game::phasing::phase_out_mutations(engine, blockers)
        .map_err(|error| workload_error(error.to_string()))?;
    apply(&mut engine.state, events, checked)?;
    if !current_combat(&engine.state)?.blockers.is_empty() || engine.state.last_known.len() != PAIRS
    {
        return Err(workload_error(
            "combat phasing lost its membership or information result",
        ));
    }
    Ok(())
}

fn apply(
    state: &mut MagicState,
    events: Vec<MagicEventKind>,
    checked: bool,
) -> Result<(), PerformanceError> {
    let events = events
        .into_iter()
        .enumerate()
        .map(|(index, kind)| CommittedEvent {
            sequence: EventSeq(state.next_event.0 + index as u64),
            provenance: EventProvenance {
                source: RulesSource::Rule(RuleTag(506_004)),
                cause: CauseRef::Rule(RuleTag(506_004)),
                parent: None,
                transaction: state.next_transaction,
            },
            visibility: VisibilityScope::Public,
            kind,
        })
        .collect::<Vec<_>>();
    if checked {
        apply_committed_batch(state, &events)
    } else {
        apply_committed_batch_production(state, &events)
    }
    .map_err(|error| workload_error(error.to_string()))
}

#[cfg(feature = "allocation-profiling")]
pub(super) fn measure_allocations(
    enforce_budgets: bool,
) -> Result<CombatAllocationReport, PerformanceError> {
    let pack = load_pack()?;
    let window = super::allocation::AllocationWindow::begin()
        .map_err(|error| workload_error(error.to_string()))?;
    let mut fixture = build_fixture(&pack)?;
    query_blockers(&fixture)?;
    phase_out(&mut fixture.engine, &fixture.blockers, false)?;
    let live = fixture::live_arena_counts(&fixture.engine.state);
    let retained_information_snapshots = fixture.engine.state.last_known.len();
    let retained = window.checkpoint();
    drop(fixture);
    let allocation =
        super::allocation::AllocationReport::from_checkpoints(retained, window.finish());
    if allocation.teardown_residue_bytes() != 0
        || allocation.preexisting_bytes_released() != 0
        || (enforce_budgets && allocation.peak_live_bytes() > 4 * 1024 * 1024)
    {
        return Err(workload_error(format!(
            "combat allocation budget or teardown failure: {allocation:?}"
        )));
    }
    Ok(CombatAllocationReport {
        live,
        retained_information_snapshots,
        allocation,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn combat_fixture_exercises_membership_restriction_and_information() {
        let report = super::run(&crate::performance::PerformanceConfig {
            query_samples: 1,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(report.counters.combat_membership_candidates, 64);
        assert_eq!(report.counters.combat_membership_removals, 32);
        assert_eq!(report.counters.captured_rule_queries, 32);
        assert_eq!(report.counters.captured_rule_effects_scanned, 32 * 256);
    }
}
