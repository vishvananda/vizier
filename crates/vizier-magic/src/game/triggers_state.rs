use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, TriggerControllerScope,
    TriggerEventKind,
};
use vizier_core::{EventSeq, ObjectId};

use super::super::EngineFault;
use super::ObservedTrigger;
use crate::game::query::RulesQuery;
use crate::state::{ObjectReference, ObjectRole, TypedValue, ZoneKind};

pub(in crate::game) fn collect_state_triggers(
    query: RulesQuery<'_>,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
    checked: bool,
) -> Result<(), EngineFault> {
    let mut characteristics_query = query.characteristic_query(checked);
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
        let characteristics = characteristics_query
            .derive_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        // Current abilities include copy and token ownership and layer-six removal.
        // Filter without allocating a second ability list or evaluating conditions
        // for battlefield objects that have no state triggers.
        let mut abilities = characteristics
            .abilities
            .iter()
            .filter_map(|ability| query.pack.catalog().ability(*ability))
            .filter(|ability| {
                ability.kind == AbilityKind::Triggered
                    && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                    && ability
                        .active_zones
                        .zones
                        .contains(&AbilityZone::Battlefield)
                    && ability
                        .trigger
                        .as_ref()
                        .is_some_and(|trigger| trigger.observes(TriggerEventKind::StateTrigger))
                    && ability.programs.resolution.is_some()
            })
            .peekable();
        if abilities.peek().is_none() {
            continue;
        }
        let controller = characteristics
            .controller
            .ok_or(EngineFault::TriggerPlayer)?;
        for ability in abilities {
            if state_trigger_waiting(query, output, ability, *source) {
                continue;
            }
            let trigger = ability
                .trigger
                .as_ref()
                .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
            if trigger.from_zone.is_some()
                || trigger.to_zone.is_some()
                || trigger.controller_scope != TriggerControllerScope::SourceController
                || trigger.exclude_source
                || trigger.subject != vizier_content_magic::TriggerSubject::Any
            {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            }
            let mut group = None;
            let holds = if let Some(
                vizier_content_magic::TriggerObservationCondition::SourceHasKeyword(keyword),
            ) = trigger.observation_condition
            {
                characteristics.keywords.contains(&keyword)
            } else if let Some(condition) = &trigger.observation_condition {
                let vizier_content_magic::TriggerObservationCondition::PermanentSet(condition) =
                    condition
                else {
                    return Err(EngineFault::TriggerConditionProgramUnhandled);
                };
                let condition = crate::state::substitute_permanent_condition(
                    query.pack.catalog(),
                    condition,
                    &characteristics.text_substitutions,
                )
                .map_err(|_| EngineFault::Characteristics)?;
                if vizier_content_magic::captured_set_sacrifice::is_ability(
                    query.pack.catalog(),
                    ability,
                ) {
                    let members = characteristics_query
                        .matched_permanent_group(*source, &condition.predicate)
                        .map_err(|_| EngineFault::Characteristics)?;
                    if members.is_empty() {
                        false
                    } else {
                        group = Some(members);
                        true
                    }
                } else {
                    characteristics_query
                        .condition_holds(*source, &condition)
                        .map_err(|_| EngineFault::Characteristics)?
                }
            } else {
                match (
                    trigger.object_filter.as_ref(),
                    trigger.intervening_condition.as_ref(),
                    trigger.condition_program,
                ) {
                    (None, Some(_), None) | (None, None, Some(_)) => {
                        super::super::trigger_condition::boundary_holds(
                            query,
                            &ObjectReference::Live(*source),
                            controller,
                            ability,
                        )?
                    }
                    _ => return Err(EngineFault::TriggerConditionProgramUnhandled),
                }
            };
            if !holds {
                continue;
            }
            let source = ObjectReference::Live(*source);
            let captured = group.map_or_else(
                || vec![TypedValue::Object(source.clone())],
                |members| {
                    members
                        .into_iter()
                        .map(|member| TypedValue::Object(ObjectReference::Live(member)))
                        .collect()
                },
            );
            output.push(ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: source.clone(),
                controller,
                caused_by,
                captured,
            });
        }
    }
    Ok(())
}

fn state_trigger_waiting(
    query: RulesQuery<'_>,
    output: &[ObservedTrigger],
    ability: &AbilityDefinition,
    source: ObjectId,
) -> bool {
    let source = ObjectReference::Live(source);
    output.iter().any(|trigger| {
        trigger.address == query.address()
            && trigger.ability.id == ability.id
            && trigger.source == source
    }) || query
        .active_flow()
        .pending_triggers
        .iter()
        .any(|trigger| matches!(&trigger.origin, crate::state::PendingTriggerOrigin::Card { ability: id, source: reference, .. } if *id == ability.id && *reference == source))
        || query
            .objects_in(query.location(ZoneKind::Stack, None))
            .iter()
            .any(|id| {
                matches!(
                    query.object(*id).map(|object| &object.role),
                    Some(ObjectRole::StackAbility(stack))
                        if stack.definition == ability.id && stack.source == source
                )
            })
}
