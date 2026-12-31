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
    // Copies and grants can change the live ability list, but every trigger
    // definition still comes from the admitted catalog. Checked walks it all.
    if !checked
        && (!query.pack.has_state_triggers()
            || query
                .battlefield_trigger_mask()
                .is_some_and(|mask| (mask & crate::state::battlefield_trigger_bits::STATE_TRIGGER) == 0))
    {
        return Ok(());
    }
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
        let mut counted = std::collections::BTreeSet::new();
        for ability in abilities {
            if !counted.insert(ability.id) {
                continue;
            }
            // Each instance waits for its own ability to leave the stack
            // (rules 113.2c and 603.8).
            let instances = query
                .ability_instance_count(*source, ability.id, &characteristics.abilities)
                .map_err(|_| EngineFault::Characteristics)?;
            let missing =
                instances.saturating_sub(state_triggers_waiting(query, output, ability, *source));
            if missing == 0 {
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
                    (None, Some(_), None)
                    | (
                        None,
                        None | Some(vizier_content_magic::TriggerConditionDefinition::Program(_)),
                        Some(_),
                    ) => {
                        // A state that needs a program is the event itself
                        // and is tested here; an intervening if is below.
                        let reference = ObjectReference::Live(*source);
                        super::super::trigger_condition::event::holds_in(
                            query,
                            &ObservedTrigger {
                                address: query.address(),
                                ability: ability.clone(),
                                source: reference.clone(),
                                controller,
                                caused_by,
                                captured: vec![TypedValue::Object(reference)],
                            },
                        )? && super::super::trigger_condition::boundary_holds(
                            query,
                            &ObjectReference::Live(*source),
                            controller,
                            ability,
                        )?
                    }
                    _ => return Err(EngineFault::TriggerConditionProgramUnhandled),
                }
            };
            // An intervening if beside the observed state is tested as the
            // ability would trigger (rule 603.4).
            if !holds
                || trigger.observation_condition.is_some()
                    && trigger.condition_program.is_some()
                    && !super::super::trigger_condition::boundary_holds(
                        query,
                        &ObjectReference::Live(*source),
                        controller,
                        ability,
                    )?
            {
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
            let observed = ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: source.clone(),
                controller,
                caused_by,
                captured,
            };
            output.extend(std::iter::repeat_n(observed, missing));
        }
    }
    Ok(())
}

/// The triggers of this ability that are observed, waiting or on the stack.
fn state_triggers_waiting(
    query: RulesQuery<'_>,
    output: &[ObservedTrigger],
    ability: &AbilityDefinition,
    source: ObjectId,
) -> usize {
    let source = ObjectReference::Live(source);
    let observed = output
        .iter()
        .filter(|trigger| {
            trigger.address == query.address()
                && trigger.ability.id == ability.id
                && trigger.source == source
        })
        .count();
    let pending = query
        .active_flow()
        .pending_triggers
        .iter()
        .filter(|trigger| matches!(&trigger.origin, crate::state::PendingTriggerOrigin::Card { ability: id, source: reference, .. } if *id == ability.id && *reference == source))
        .count();
    let stacked = query
        .objects_in(query.location(ZoneKind::Stack, None))
        .iter()
        .filter(|id| {
            matches!(
                query.object(**id).map(|object| &object.role),
                Some(ObjectRole::StackAbility(stack))
                    if stack.definition == ability.id && stack.source == source
            )
        })
        .count();
    observed + pending + stacked
}
