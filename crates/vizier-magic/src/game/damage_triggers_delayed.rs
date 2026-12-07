//! Repeated damage watchers keep the watched incarnation and original controller.
use super::{DamageEvent, EngineFault, EventSeq, ObservedTrigger, RulesQuery, TypedValue};
use crate::state::{EffectKind, RulesSource};

pub(super) fn collect(
    query: RulesQuery<'_>,
    damage: &DamageEvent,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    for (_, effect) in query.effects() {
        let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
            continue;
        };
        if delayed.event_kind != super::super::schedule::CATALOG_DAMAGE_SCHEDULE
            || effect
                .flow
                .is_some_and(|flow| flow != query.active_flow_id())
            || !query.duration_active(&effect.duration)
        {
            continue;
        }
        let [TypedValue::Object(watched)] = effect.captured.as_slice() else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        let ability = query
            .pack
            .catalog()
            .ability(delayed.ability)
            .ok_or(EngineFault::AbilityDefinition)?;
        if !vizier_content_magic::delayed_damage_life_gain::is_linked_payload(
            query.pack.catalog(),
            ability,
        ) {
            return Err(EngineFault::UnsupportedTriggerEffect);
        }
        let total = damage
            .assignments
            .iter()
            .filter(|assignment| assignment.source == *watched)
            .try_fold(crate::state::GameInt::ZERO, |total, assignment| {
                total
                    .checked_add(super::assignment_total(query, assignment)?)
                    .map_err(|_| EngineFault::ProgramEvaluation)
            })?;
        if total <= crate::state::GameInt::ZERO {
            continue;
        }
        let controller = effect.controller.ok_or(EngineFault::TriggerPlayer)?;
        let RulesSource::Object(source) = &effect.source else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: source.clone(),
            controller,
            caused_by,
            captured: vec![TypedValue::Player(controller), TypedValue::Integer(total)],
        });
    }
    Ok(())
}
