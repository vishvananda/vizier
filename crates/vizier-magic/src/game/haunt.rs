//! CR 702.55: a haunt link retains two exact incarnations. Zone movement and
//! target legality remain owned by the ordinary zone and trigger procedures.
use super::query::RulesQuery;
use super::triggers::observation::{ObservedZoneChange, TriggerSource};
use super::{EngineFault, MagicEngine};
use crate::state::{
    Duration, EffectKind, EffectKindId, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    RegionPlacement, RuleTag, RulesSource, ScheduledEffect, StackAbilityState, TargetRef,
    ZoneChangeRequest, ZoneKind,
};
use vizier_content_magic::{AbilityDefinition, AbilityZone, TriggerObservationCondition};
use vizier_core::ObjectId;

#[path = "haunt_sources.rs"]
mod trigger_sources;
pub(super) use trigger_sources::sources;

pub(super) const OPERATION: EffectKindId = EffectKindId(12);
pub(super) const RULE: RuleTag = RuleTag(702_055);

pub(super) fn keyword(query: RulesQuery<'_>, ability: &AbilityDefinition) -> bool {
    ability
        .programs
        .resolution
        .and_then(|id| query.pack.catalog().program(id))
        .is_some_and(|program| {
            program
                .required_capabilities
                .contains(&vizier_rules::Capability::CoreAction(
                    vizier_rules::ActionKind::Haunt,
                ))
                && *program == vizier_content_magic::haunt_program::program()
        })
}

pub(super) fn identity(query: RulesQuery<'_>, reference: &ObjectReference) -> Option<ObjectId> {
    query.reference_object(reference).map(|object| object.id)
}

pub(super) fn matches_observation(
    query: RulesQuery<'_>,
    source: &TriggerSource,
    ability: &AbilityDefinition,
    observation: &ObservedZoneChange,
) -> bool {
    if keyword(query, ability) {
        return observation.from == Some(AbilityZone::Battlefield)
            || (observation.from == Some(AbilityZone::Stack)
                && source.stack_source
                && query
                    .active_flow()
                    .stack
                    .resolving
                    .as_ref()
                    .and_then(|reference| identity(query, reference))
                    == Some(observation.old_object));
    }
    if ability
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.observation_condition.as_ref())
        != Some(&TriggerObservationCondition::HauntedCreatureDies)
    {
        return true;
    }
    if !observation.creature
        || observation.from != Some(AbilityZone::Battlefield)
        || observation.to != Some(AbilityZone::Graveyard)
    {
        return false;
    }
    query.effects().any(|(_, effect)| {
        let EffectKind::Scheduled(link) = &effect.kind else {
            return false;
        };
        link.operation == OPERATION
            && link.event_kind == RULE
            && effect.source == RulesSource::Object(source.reference.clone())
            && link
                .tracked
                .iter()
                .any(|reference| identity(query, reference) == Some(observation.old_object))
    })
}

pub(super) fn plan(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    card: &ObjectReference,
    target: &TargetRef,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let (ObjectReference::Live(card), TargetRef::Object(target)) = (card, target) else {
        return Ok(Vec::new());
    };
    let query = engine.rules_query();
    let Some(object) = query.object(*card) else {
        return Ok(Vec::new());
    };
    let Some(owner) = query.owner(*card) else {
        return Err(EngineFault::CreatureOwner);
    };
    if object.location != query.location(ZoneKind::Graveyard, Some(owner))
        || query
            .object(*target)
            .is_none_or(|row| row.location != query.location(ZoneKind::Battlefield, None))
    {
        return Ok(Vec::new());
    }
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            *card,
            query.address().game,
            query.location(ZoneKind::Exile, None),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .map_err(|_| EngineFault::ZoneChange)?;
    let exiled = batch
        .transitions
        .iter()
        .flat_map(|row| &row.successors)
        .find(|row| row.object.location == query.location(ZoneKind::Exile, None))
        .map(|row| row.object.id);
    let mut mutations = vec![MagicEventKind::ZoneChanged(batch)];
    if let Some(exiled) = exiled {
        let id = engine
            .state
            .effects()
            .next_ids(1)
            .map_err(|_| EngineFault::EffectIdentity)?[0];
        mutations.push(MagicEventKind::EffectCreated(Box::new(EffectState {
            id,
            game: query.address().game,
            flow: Some(engine.active_flow_id()),
            source: RulesSource::Object(ObjectReference::Live(exiled)),
            controller: Some(ability.controller),
            created_at: engine.state.next_timestamp,
            duration: Duration::Permanent,
            program: ability.program,
            kind: EffectKind::Scheduled(ScheduledEffect {
                operation: OPERATION,
                event_kind: RULE,
                armed_at: engine.state.next_event,
                tracked: vec![ObjectReference::Live(*target)],
            }),
            captured: vec![],
        })));
    }
    Ok(mutations)
}

pub(super) fn removals(query: RulesQuery<'_>) -> Vec<MagicEventKind> {
    if !query.has_effects() {
        return Vec::new();
    }
    query.effects().filter_map(|(id, effect)| {
        let EffectKind::Scheduled(link) = &effect.kind else { return None; };
        if link.operation != OPERATION || link.event_kind != RULE { return None; }
        let current = |reference: &ObjectReference, zone| {
            matches!(reference, ObjectReference::Live(object)
                if query.object(*object).is_some_and(|object| object.location == query.location(zone, None)))
        };
        let active = matches!(&effect.source, RulesSource::Object(source) if current(source, ZoneKind::Exile))
            && matches!(link.tracked.as_slice(), [target] if current(target, ZoneKind::Battlefield));
        (!active).then_some(MagicEventKind::EffectRemoved { effect: id, before: Box::new(effect.clone()) })
    }).collect()
}

#[cfg(test)]
#[path = "haunt_tests.rs"]
pub(crate) mod tests;
