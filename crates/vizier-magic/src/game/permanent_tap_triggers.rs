use vizier_content_magic::{
    AbilityTrait, SourceTapCondition, TriggerControllerScope, TriggerSubject,
};
use vizier_core::{EventSeq, ObjectId};
use vizier_rules::ValueType;

use super::EngineFault;
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::triggers::ObservedTrigger;
use crate::state::{
    EffectKind, MagicEventKind, MagicState, ObjectReference, ObjectRole, PermanentState,
    RulesSource, TypedValue, ZoneKind,
};

use super::trigger_once_each_turn as limit;

pub(super) struct TapObservation<'a> {
    pub(super) object: ObjectId,
    pub(super) before: &'a PermanentState,
    pub(super) after: &'a PermanentState,
    pub(super) caused_by: EventSeq,
}

#[cfg(test)]
pub(super) fn collect(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    observation: &TapObservation<'_>,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    collect_with_removals(
        state,
        RulesEnvironment::new(pack, rules, None),
        observation,
        output,
        &mut Vec::new(),
    )
}

pub(super) fn collect_with_removals(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    observation: &TapObservation<'_>,
    output: &mut Vec<ObservedTrigger>,
    removals: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let tapped = observation.object;
    let game = state
        .objects()
        .get(tapped)
        .ok_or(EngineFault::ZoneTriggerRegion)?
        .game;
    let context = state
        .active_or_enclosing_flow(game)
        .ok_or(EngineFault::ZoneTriggerRegion)?;
    collect_in_flow_with_removals(
        queries
            .for_flow(state, context.address())
            .map_err(|_| EngineFault::ZoneTriggerRegion)?,
        observation,
        output,
        removals,
    )
}

pub(super) fn collect_in_flow(
    query: RulesQuery<'_>,
    observation: &TapObservation<'_>,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    collect_in_flow_with_removals(query, observation, output, &mut Vec::new())
}

pub(super) fn collect_in_flow_with_removals(
    query: RulesQuery<'_>,
    observation: &TapObservation<'_>,
    output: &mut Vec<ObservedTrigger>,
    removals: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if observation.after.phased_out || observation.before.phased_out {
        return Ok(());
    }
    if observation.before.tapped && !observation.after.tapped {
        collect_source_release_triggers(query, observation, output, removals)?;
    }
    if observation.before.tapped == observation.after.tapped {
        return Ok(());
    }
    let event = if observation.after.tapped {
        vizier_content_magic::TriggerEventKind::PermanentTapped
    } else {
        vizier_content_magic::TriggerEventKind::BecomesUntapped
    };
    let tapped = observation.object;
    let tapped_current = query
        .current_characteristics_shared(tapped)
        .map_err(|_| EngineFault::Characteristics)?;
    let tapped_controller = tapped_current
        .controller
        .ok_or(EngineFault::TriggerPlayer)?;
    let battlefield = query
        .optional_location(ZoneKind::Battlefield, None)
        .ok_or(EngineFault::ZoneTriggerRegion)?;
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
        let abilities =
            super::combat_trigger_definitions::definitions_with_query(query, *source, event)?;
        if abilities.is_empty() {
            continue;
        }
        let controller = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?
            .controller
            .ok_or(EngineFault::TriggerPlayer)?;
        for ability in abilities {
            let trigger = ability
                .trigger
                .as_ref()
                .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
            if trigger.step.is_some()
                || trigger.source_tap_condition != SourceTapCondition::Any
                || trigger.from_zone.is_some()
                || trigger.to_zone.is_some()
                || trigger.exclude_source
            {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            }
            if !super::trigger_condition::boundary_holds(
                query,
                &ObjectReference::Live(*source),
                controller,
                ability,
            )? {
                continue;
            }
            let filter = trigger.object_filter.as_ref().map(|predicate| {
                super::text_words::ability_predicate(
                    query,
                    &ObjectReference::Live(*source),
                    ability.id,
                    predicate,
                )
            });
            let matches = match (trigger.controller_scope, trigger.subject, filter.as_deref()) {
                (TriggerControllerScope::SourceController, TriggerSubject::Source, None) => {
                    *source == tapped
                }
                (
                    TriggerControllerScope::Any,
                    TriggerSubject::AttachedObject | TriggerSubject::DamageRecipientAttachedObject,
                    None,
                ) => {
                    ability.traits.contains(&AbilityTrait::UsesAttachedObject)
                        && query.attached_object(*source) == Some(tapped)
                }
                (
                    TriggerControllerScope::Any,
                    TriggerSubject::AttachedObject | TriggerSubject::DamageRecipientAttachedObject,
                    Some(predicate),
                ) => {
                    ability.traits.contains(&AbilityTrait::UsesAttachedObject)
                        && query.attached_object(*source) == Some(tapped)
                        && permanent_filter_matches(predicate, &tapped_current)
                            .ok_or(EngineFault::TriggerConditionProgramUnhandled)?
                }
                (TriggerControllerScope::Any, TriggerSubject::Any, None) => true,
                (TriggerControllerScope::Any, TriggerSubject::Any, Some(predicate)) => {
                    permanent_filter_matches(predicate, &tapped_current)
                        .ok_or(EngineFault::TriggerConditionProgramUnhandled)?
                }
                (
                    TriggerControllerScope::OpponentOfSourceController,
                    TriggerSubject::Any,
                    Some(predicate),
                ) => {
                    query.players_are_opponents(controller, tapped_controller)
                        && permanent_filter_matches(predicate, &tapped_current)
                            .ok_or(EngineFault::TriggerConditionProgramUnhandled)?
                }
                _ => return Err(EngineFault::TriggerConditionProgramUnhandled),
            };
            if !matches {
                continue;
            }
            let captured_player = match trigger.controller_scope {
                TriggerControllerScope::Any => tapped_controller,
                TriggerControllerScope::OpponentOfSourceController
                | TriggerControllerScope::SourceController => controller,
                TriggerControllerScope::AttachedController
                | TriggerControllerScope::ChosenPlayer => unreachable!("validated shape"),
            };
            let mut captured = vec![TypedValue::Player(captured_player)];
            let captures_subject = ability
                .programs
                .resolution
                .and_then(|program| query.pack.catalog().program(program))
                .is_some_and(|program| {
                    program
                        .parameters
                        .iter()
                        .any(|parameter| parameter.value_type == ValueType::Object)
                });
            if matches!(
                trigger.subject,
                TriggerSubject::Any
                    | TriggerSubject::AttachedObject
                    | TriggerSubject::DamageRecipientAttachedObject
            ) && captures_subject
            {
                captured.push(TypedValue::Object(ObjectReference::Live(tapped)));
            }
            let count = limit::admit(query, *source, ability, removals)?;
            for _ in 0..count {
                output.push(ObservedTrigger {
                    address: query.address(),
                    ability: ability.clone(),
                    source: ObjectReference::Live(*source),
                    controller,
                    caused_by: observation.caused_by,
                    captured: captured.clone(),
                });
            }
        }
    }
    Ok(())
}

fn collect_source_release_triggers(
    query: RulesQuery<'_>,
    observation: &TapObservation<'_>,
    output: &mut Vec<ObservedTrigger>,
    removals: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let tapped = observation.object;
    for (id, effect) in query.effects() {
        let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
            continue;
        };
        if delayed.event_kind != crate::game::schedule::CATALOG_EVENT_SCHEDULE
            || effect.flow.is_some_and(|flow| flow != query.address().flow)
            || !query.duration_active(&effect.duration)
        {
            continue;
        }
        let Some(ability) = query.pack.catalog().ability(delayed.ability) else {
            return Err(EngineFault::AbilityDefinition);
        };
        let Some(trigger) = ability.trigger.as_ref() else {
            return Err(EngineFault::ZoneTriggerMissingMetadata);
        };
        if !trigger.observes(vizier_content_magic::TriggerEventKind::BecomesUntapped) {
            continue;
        }
        let Some(TypedValue::Object(ObjectReference::Live(tracked))) = effect.captured.last()
        else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        if *tracked != tapped {
            continue;
        }
        let RulesSource::Object(source) = &effect.source else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        let Some(controller) = effect.controller else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: source.clone(),
            controller,
            caused_by: observation.caused_by,
            captured: effect.captured[..effect.captured.len() - 1].to_vec(),
        });
        removals.push(MagicEventKind::EffectRemoved {
            effect: id,
            before: effect.clone(),
        });
    }
    Ok(())
}

fn permanent_filter_matches(
    predicate: &vizier_content_magic::TargetPredicate,
    current: &crate::state::CurrentCharacteristics,
) -> Option<bool> {
    match predicate {
        vizier_content_magic::TargetPredicate::PermanentTypes(types) if !types.is_empty() => Some(
            types
                .iter()
                .any(|card_type| current.type_line.card_types.contains(card_type)),
        ),
        vizier_content_magic::TargetPredicate::PermanentSubtypes(subtypes)
            if !subtypes.is_empty() =>
        {
            Some(
                subtypes
                    .iter()
                    .any(|subtype| current.type_line.subtypes.contains(subtype)),
            )
        }
        _ => None,
    }
}
