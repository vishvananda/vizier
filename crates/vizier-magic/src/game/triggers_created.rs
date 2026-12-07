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

pub(in crate::game) fn collect_created_triggers(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    created: ObjectId,
    caused_by: EventSeq,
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
            spell_copy::collect(query, created, caused_by, output)?;
            super::super::token_creation_reflexive::collect(query, created, caused_by, output)?;
            if let Some(observed) = observation::created_observation(query, created)? {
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
                    caused_by,
                    || Ok(vec![observed]),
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

pub(in crate::game) fn collect_face_up_triggers(
    state: &MagicState,
    queries: crate::game::query_environment::RulesEnvironment<'_>,
    object: ObjectId,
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
                for id in characteristics.abilities.iter().copied() {
                    let Some(ability) = query.pack.catalog().ability(id) else {
                        continue;
                    };
                    if ability.kind != vizier_content_magic::AbilityKind::Triggered
                        || !ability
                            .traits
                            .contains(&vizier_content_magic::AbilityTrait::TriggeredAbility)
                        || ability.programs.resolution.is_none()
                        || !ability
                            .active_zones
                            .zones
                            .contains(&vizier_content_magic::AbilityZone::Battlefield)
                        || !ability.trigger.as_ref().is_some_and(|trigger| {
                            trigger.observes(vizier_content_magic::TriggerEventKind::TurnsFaceUp)
                        })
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
