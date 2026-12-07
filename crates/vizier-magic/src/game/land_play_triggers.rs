use vizier_content_magic::{SourceTapCondition, TriggerControllerScope, TriggerSubject};
use vizier_core::{EventSeq, PlayerId};

use super::EngineFault;
use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use crate::state::{ObjectReference, ObjectRole, PlayerTurnUsage, TypedValue, ZoneKind};

pub(super) struct LandPlayObservation<'a> {
    pub(super) player: PlayerId,
    pub(super) before: &'a PlayerTurnUsage,
    pub(super) after: &'a PlayerTurnUsage,
    pub(super) caused_by: EventSeq,
}

pub(super) fn collect(
    query: RulesQuery<'_>,
    observation: &LandPlayObservation<'_>,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let Ok(expected) = observation.before.lands_played.checked_add(1_i64.into()) else {
        return Err(EngineFault::LandCountOverflow);
    };
    if observation.before.lands_played < crate::state::GameInt::from(1_i64)
        || observation.after.lands_played != expected
    {
        return Ok(());
    }
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for source in query.objects_in(battlefield) {
        let Some(object) = query.object(*source) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let Some(definition) = super::trigger_reference::card_definition(object) else {
            continue;
        };
        let controller = query
            .current_characteristics(*source)
            .map_err(|_| EngineFault::Characteristics)?
            .controller
            .ok_or(EngineFault::TriggerPlayer)?;
        if controller != observation.player {
            continue;
        }
        for ability in query.pack.land_play_trigger_definitions(definition) {
            let trigger = ability
                .trigger
                .as_ref()
                .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
            if trigger.condition_program.is_some()
                || trigger.step.is_some()
                || trigger.source_tap_condition != SourceTapCondition::Any
                || trigger.intervening_condition.is_some()
                || trigger.from_zone.is_some()
                || trigger.to_zone.is_some()
                || trigger.object_filter.is_some()
                || trigger.controller_scope != TriggerControllerScope::SourceController
                || trigger.exclude_source
                || trigger.subject != TriggerSubject::Any
                || ability.resolution_payment.is_some()
                || ability.resolution_sacrifice.is_some()
            {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            }
            output.push(ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: ObjectReference::Live(*source),
                controller,
                caused_by: observation.caused_by,
                captured: vec![TypedValue::Player(controller)],
            });
        }
    }
    Ok(())
}
