//! Observe the declaration event after its costs, attacking facts and taps.
//! Preview uses the canonical reducer and leaves the authoritative root unchanged.
use super::super::command::BoundaryPlan;
use super::super::trigger_rule::{Cause, Rules};
use super::super::triggers::ObservedTrigger;
use super::super::{EngineFault, MagicCommandMeta, MagicEngine};
use crate::state::{AttackOrigin, ObjectReference, ObjectRole, RulesSource};
use std::collections::BTreeSet;
use vizier_content_magic::TriggerObservationCondition;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn observe(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    attackers: &[ObjectId],
    defender: PlayerId,
    boundary: &BoundaryPlan,
) -> Result<Vec<ObservedTrigger>, EngineFault> {
    if attackers.is_empty() {
        return Ok(Vec::new());
    }
    let caused_by = engine.state.next_event;
    // The state before the declaration says who attacked earlier this turn.
    let turn = Some(engine.active_flow().turn.turn);
    let attacked_before = attackers
        .iter()
        .copied()
        .filter(|attacker| {
            matches!(
                engine.state.objects().get(*attacker).map(|row| &row.role),
                Some(ObjectRole::Permanent(permanent))
                    if permanent.last_declared_attacker_turn == turn
            )
        })
        .collect::<BTreeSet<_>>();
    let staged = engine.preview_boundary_prefix(
        meta,
        RulesSource::Rule(super::DECLARATION),
        boundary.clone(),
    )?;
    engine.query_staged_state(
        staged,
        |query| -> Result<Vec<ObservedTrigger>, EngineFault> {
            let assignments = query
                .active_flow()
                .combat
                .as_ref()
                .map_or(&[][..], |combat| combat.attackers.as_slice());
            let declared: Vec<_> = assignments
                .iter()
                .filter(|assignment| {
                    assignment.origin == AttackOrigin::Declared
                        && attackers.contains(&assignment.attacker)
                })
                .map(|assignment| assignment.attacker)
                .collect();
            let mut observed = super::super::combat_partition::observe_declared_attackers(
                query,
                &declared,
                defender,
                caused_by,
                assignments,
            )?;
            observed.retain(|trigger| !attacked_again(trigger, &attacked_before));
            if query.pack.has_trigger_rules() {
                // The declaration is one event, and every attacker is a cause.
                let causes = declared
                    .iter()
                    .map(|&attacker| Cause::attack(attacker))
                    .collect::<Vec<_>>();
                let rules = query.rules_query();
                Rules::current(rules)?.apply(rules, &mut observed, 0, &causes);
            }
            Ok(observed)
        },
    )
}

/// Whether the ability waits for the first attack of its source and the
/// source attacked earlier this turn.
fn attacked_again(trigger: &ObservedTrigger, attacked_before: &BTreeSet<ObjectId>) -> bool {
    trigger.ability.trigger.as_ref().is_some_and(|definition| {
        definition.observation_condition == Some(TriggerObservationCondition::FirstAttackThisTurn)
    }) && matches!(
        trigger.source,
        ObjectReference::Live(source) if attacked_before.contains(&source)
    )
}
