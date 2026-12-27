//! Observe entry triggers for objects created directly on the battlefield.
#[path = "triggers_spell_copy.rs"]
mod spell_copy;

#[cfg(test)]
pub(super) use spell_copy::tests::copies_trigger_for_the_copier_once_and_do_not_count_as_casts;

use vizier_core::{EventSeq, ObjectId};

use super::{EngineFault, ObservedTrigger, observation, zone};
use crate::game::query::RulesQuery;
use crate::state::{
    CharacteristicRules, GameInstanceStatus, MagicEventKind, MagicState, ObjectReference,
    ObjectRole, ZoneChangeBatch, ZoneKind,
};

/// Observe objects that were created at the same time as one event, so an
/// ability that triggers once sees all of them.
pub(in crate::game) fn collect_created_triggers(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    created: &[(ObjectId, EventSeq)],
    output: &mut Vec<ObservedTrigger>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut removals = Vec::new();
    let mut address = state.active_flow_address();
    loop {
        let context = state
            .flow_context(address)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        if matches!(context.instance().status, GameInstanceStatus::Running) {
            let query = RulesQuery::for_flow(state, context.address(), pack, rules)
                .map_err(|_| EngineFault::ZoneTriggerRegion)?;
            let mut observed = Vec::new();
            for &(object, caused_by) in created {
                let copied = output.len();
                spell_copy::collect(query, object, caused_by, output)?;
                crate::game::trigger_rule::apply_caused(
                    query,
                    output,
                    copied,
                    &[crate::game::trigger_rule::Cause::cast_or_copy(
                        crate::state::ObjectReference::Live(object),
                    )],
                )?;
                super::super::token_creation_reflexive::collect(query, object, caused_by, output)?;
                observed.extend(observation::created_observation(query, object)?);
            }
            if let Some((_, caused_by)) = created.last().filter(|_| !observed.is_empty()) {
                let empty = ZoneChangeBatch {
                    game: address.game,
                    simultaneous: false,
                    transitions: Vec::new(),
                    relations: Vec::new(),
                    records: Vec::new(),
                    entry_attachment: None,
                };
                zone::collect_in_flow(
                    query,
                    &empty,
                    *caused_by,
                    || Ok(observed),
                    output,
                    &mut removals,
                    &mut super::DepartureLimits::default(),
                )?;
            }
        }
        let Some(parent) = &context.instance().parent else {
            break;
        };
        address = crate::state::FlowAddress {
            game: parent.game,
            flow: parent.flow,
        };
    }
    Ok(removals)
}

/// The triggers on one permanent that turned face up or transformed: its own
/// abilities as they are after the change, and the abilities that describe it.
pub(in crate::game) fn collect_face_triggers(
    state: &MagicState,
    queries: crate::game::query_environment::RulesEnvironment<'_>,
    (event, object): (vizier_content_magic::TriggerEventKind, ObjectId),
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let mut address = state.active_flow_address();
    loop {
        let context = state
            .flow_context(address)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        if matches!(context.instance().status, GameInstanceStatus::Running) {
            let query = queries
                .for_flow(state, context.address())
                .map_err(|_| EngineFault::ZoneTriggerRegion)?;
            if let Some(source) = query.object(object)
                && source.game == address.game
                && query.optional_location(ZoneKind::Battlefield, None) == Some(source.location)
                && matches!(&source.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                && source
                    .representation
                    .card_like()
                    .is_some_and(|card| card.face.face_down.is_none())
            {
                let characteristics = query
                    .current_characteristics_shared(object)
                    .map_err(|_| EngineFault::Characteristics)?;
                let controller = characteristics
                    .controller
                    .ok_or(EngineFault::CreatureOwner)?;
                for ability in query
                    .ability_instances(object, &characteristics.abilities, |ability| {
                        ability
                            .trigger
                            .as_ref()
                            .is_some_and(|trigger| trigger.observes(event))
                    })
                    .map_err(|_| EngineFault::Characteristics)?
                {
                    if ability.kind != vizier_content_magic::AbilityKind::Triggered
                        // The scan below observes each described subject.
                        || ability
                            .trigger
                            .as_ref()
                            .is_some_and(|trigger| trigger.described_subject().is_some())
                        || !ability
                            .traits
                            .contains(&vizier_content_magic::AbilityTrait::TriggeredAbility)
                        || ability.programs.resolution.is_none()
                        || !ability
                            .active_zones
                            .zones
                            .contains(&vizier_content_magic::AbilityZone::Battlefield)
                    {
                        continue;
                    }
                    output.push(ObservedTrigger {
                        address: query.address(),
                        ability: ability.clone(),
                        source: ObjectReference::Live(object),
                        controller,
                        caused_by,
                        captured: Vec::new(),
                    });
                }
                observe_described(query, (event, object), caused_by, output)?;
            }
        }
        let Some(parent) = &context.instance().parent else {
            break;
        };
        address = crate::state::FlowAddress {
            game: parent.game,
            flow: parent.flow,
        };
    }
    Ok(())
}

/// "Whenever a permanent you control is turned face up": one trigger of each
/// ability whose filter describes that permanent. One scan of the battlefield
/// sources serves the event.
fn observe_described(
    query: RulesQuery<'_>,
    (event, object): (vizier_content_magic::TriggerEventKind, ObjectId),
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let battlefield = query
        .optional_location(ZoneKind::Battlefield, None)
        .ok_or(EngineFault::ZoneTriggerRegion)?;
    for source in query.battlefield_ability_sources(battlefield) {
        if !query.object(*source).is_some_and(
            |value| matches!(&value.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
        ) {
            continue;
        }
        let abilities =
            crate::game::combat_trigger_definitions::definitions_with_query(query, *source, event)?;
        if abilities.is_empty() {
            continue;
        }
        let controller = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?
            .controller
            .ok_or(EngineFault::TriggerPlayer)?;
        for ability in abilities {
            if let Some(watcher) =
                crate::game::described_subjects::Watcher::of(query, *source, controller, ability)
            {
                watcher.observe(&[object], caused_by, output);
            }
        }
    }
    Ok(())
}
