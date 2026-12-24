//! Observe the semantic collection event once, independently of individual exiles.

use super::EngineFault;
use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use crate::state::{
    CommittedEvent, MagicEventKind, MagicState, ObjectReference, ObjectRole, ZoneKind,
};
use vizier_content_magic::{TriggerControllerScope, TriggerEventKind, TriggerSubject};

pub(super) fn collect(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let MagicEventKind::EvidenceCollected {
        game,
        player,
        ref reflexive,
    } = event.kind
    else {
        return Ok(());
    };
    let flow = state
        .active_or_enclosing_flow(game)
        .ok_or(EngineFault::ZoneTriggerRegion)?;
    let query = RulesQuery::for_flow(state, flow.address(), pack, rules)
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    if let Some((source, definition)) = reflexive {
        let ability = pack
            .catalog()
            .ability(*definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        output.push(ObservedTrigger {
            address: query.address(),
            source: source.clone(),
            ability: ability.clone(),
            controller: player,
            caused_by: event.sequence,
            captured: Vec::new(),
        });
    }
    let battlefield = query
        .optional_location(ZoneKind::Battlefield, None)
        .ok_or(EngineFault::ZoneTriggerRegion)?;
    for object in query.objects_in(battlefield) {
        if !query.object(*object).is_some_and(|object| {
            matches!(&object.role,
            ObjectRole::Permanent(permanent) if !permanent.phased_out)
        }) {
            continue;
        }
        let current = query
            .current_characteristics(*object)
            .map_err(|_| EngineFault::Characteristics)?;
        let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        for ability in query
            .ability_instances(*object, &current.abilities, |ability| {
                ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(TriggerEventKind::EvidenceCollected))
            })
            .map_err(|_| EngineFault::Characteristics)?
        {
            let Some(trigger) = ability.trigger.as_ref() else {
                continue;
            };
            if trigger.subject != TriggerSubject::Any
                || trigger.object_filter.is_some()
                || trigger.condition_program.is_some()
                || trigger.intervening_condition.is_some()
            {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            }
            let matches = match trigger.controller_scope {
                TriggerControllerScope::SourceController => controller == player,
                TriggerControllerScope::OpponentOfSourceController => {
                    query.players_are_opponents(controller, player)
                }
                TriggerControllerScope::Any => true,
                TriggerControllerScope::ChosenPlayer
                | TriggerControllerScope::AttachedController => {
                    return Err(EngineFault::TriggerConditionProgramUnhandled);
                }
            };
            if matches {
                output.push(ObservedTrigger {
                    address: query.address(),
                    source: ObjectReference::Live(*object),
                    ability: ability.clone(),
                    controller,
                    caused_by: event.sequence,
                    captured: Vec::new(),
                });
            }
        }
    }
    Ok(())
}
