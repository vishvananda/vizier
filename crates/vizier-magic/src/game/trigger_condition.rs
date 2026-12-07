use vizier_content_magic::{
    AbilityDefinition, SourceTapCondition, TriggerConditionDefinition, TriggerDefinition,
};
use vizier_rules::ProgramKind;

use super::evaluator::{EvaluationError, evaluate_verified};
#[path = "trigger_condition_parameters.rs"]
mod parameters;
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use crate::state::{
    MagicState, ObjectReference, ObjectRole, PermanentState, StackAbilityState, ZoneKind,
};

pub(super) fn retain_intervening_triggers(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    triggers: &mut Vec<super::triggers::ObservedTrigger>,
) -> Result<(), super::EngineFault> {
    let mut retained = Vec::with_capacity(triggers.len());
    for observed in triggers.drain(..) {
        let query = queries
            .for_flow(state, observed.address)
            .map_err(|_| super::EngineFault::InvalidInFlightCursor)?;
        if matches!(
            query.active_game().status,
            crate::state::GameInstanceStatus::Running
        ) && boundary_holds_with_captures(
            query,
            &observed.source,
            observed.controller,
            &observed.ability,
            &observed.captured,
        )? && super::soulbond::captured_condition(
            query,
            &observed.source,
            observed.controller,
            observed
                .ability
                .trigger
                .as_ref()
                .ok_or(super::EngineFault::ZoneTriggerMissingMetadata)?,
            &observed.captured,
        )? {
            retained.push(observed);
        }
    }
    *triggers = retained;
    Ok(())
}

pub(super) fn resolution_holds<'a>(
    query: impl Into<RulesQuery<'a>>,
    ability: &StackAbilityState,
    trigger: &TriggerDefinition,
) -> bool {
    let query = query.into();
    if query.reference_object(&ability.source).is_none() {
        return false;
    }
    let source_holds = if trigger.source_tap_condition == SourceTapCondition::Any {
        true
    } else {
        query
            .reference_object(&ability.source)
            .and_then(|object| match &object.role {
                ObjectRole::Permanent(permanent) => Some(permanent),
                _ => None,
            })
            .is_some_and(|permanent| source_holds(trigger.source_tap_condition, permanent))
    };
    source_holds
        && super::soulbond::captured_condition(
            query,
            &ability.source,
            ability.controller,
            trigger,
            &ability.captured,
        )
        .unwrap_or(false)
        && intervening_holds(query, &ability.source, ability.controller, trigger).unwrap_or(false)
        && condition_program_holds(
            query,
            &ability.source,
            ability.controller,
            trigger,
            &ability.captured,
            ability.definition,
        )
        .unwrap_or(false)
}

pub(super) fn boundary_holds(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    controller: vizier_core::PlayerId,
    ability: &AbilityDefinition,
) -> Result<bool, super::EngineFault> {
    boundary_holds_with_captures(query, source, controller, ability, &[])
}

pub(super) fn boundary_holds_with_captures(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    controller: vizier_core::PlayerId,
    ability: &AbilityDefinition,
    captured: &[crate::state::TypedValue],
) -> Result<bool, super::EngineFault> {
    if query.reference_object(source).is_none() {
        return Ok(false);
    }
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(super::EngineFault::ZoneTriggerMissingMetadata)?;
    Ok(intervening_holds(query, source, controller, trigger)?
        && condition_program_holds(query, source, controller, trigger, captured, ability.id)?)
}

/// Evaluates the typed condition on its source, controller or attached subject,
/// and on the captured observed incarnation when the program declares that input.
fn condition_program_holds(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    controller: vizier_core::PlayerId,
    trigger: &TriggerDefinition,
    captured: &[crate::state::TypedValue],
    ability: vizier_content_magic::AbilityDefId,
) -> Result<bool, super::EngineFault> {
    let Some(program) = trigger.condition_program else {
        return Ok(true);
    };
    let (program, verification) = query
        .pack
        .verified_program(program)
        .ok_or(super::EngineFault::AbilityProgram)?;
    if program.kind != ProgramKind::TriggerCondition {
        return Err(super::EngineFault::TriggerConditionProgramUnhandled);
    }
    let Some(parameters) = parameters::for_program(
        query, source, controller, trigger, program, captured, ability,
    )?
    else {
        return Ok(false);
    };
    match evaluate_verified(
        &query,
        query.pack.ruleset(),
        program,
        verification,
        parameters,
    ) {
        Ok(effects) if effects.is_empty() => Ok(true),
        Ok(_) => Err(super::EngineFault::TriggerConditionProgramUnhandled),
        Err(EvaluationError::ExplicitFailure(_)) => Ok(false),
        Err(_) => Err(super::EngineFault::ProgramEvaluation),
    }
}

fn intervening_holds(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    controller: vizier_core::PlayerId,
    trigger: &TriggerDefinition,
) -> Result<bool, super::EngineFault> {
    let Some(condition) = &trigger.intervening_condition else {
        return Ok(true);
    };
    match condition {
        TriggerConditionDefinition::SourceHasNoCounter { counter } => Ok(
            super::source_counter_condition::holds(query, source, *counter),
        ),
        TriggerConditionDefinition::SoulbondAvailable => {
            super::soulbond::source_available(query, source, controller)
        }
        TriggerConditionDefinition::NoSpellsCastLastTurn => Ok(query
            .active_game()
            .players
            .values()
            .all(|player| player.turn_usage.previous_turn_spells_cast.get() == 0)),
        TriggerConditionDefinition::PlayerCastTwoOrMoreSpellsLastTurn => Ok(query
            .active_game()
            .players
            .values()
            .any(|player| player.turn_usage.previous_turn_spells_cast.get() >= 2)),
        TriggerConditionDefinition::SourceNotSolved => {
            Ok(query.reference_object(source).is_some_and(|object| {
                !object
                    .designations
                    .iter()
                    .any(|d| d.kind == crate::state::SOLVED_DESIGNATION)
            }))
        }
        TriggerConditionDefinition::SourceTributeNotPaid => {
            Ok(query.reference_object(source).is_some_and(|object| {
                !object.designations.iter().any(|d| {
                    d.kind == crate::state::CHOSEN_INTEGER_DESIGNATION
                        && d.slot == vizier_content_magic::tribute::PAID_SLOT
                        && d.value == crate::state::TypedValue::Integer(1.into())
                })
            }))
        }
        TriggerConditionDefinition::SourceNotRenowned => {
            Ok(query.reference_object(source).is_some_and(|object| {
                !object
                    .designations
                    .iter()
                    .any(|d| d.kind == crate::state::RENOWNED_DESIGNATION)
            }))
        }
        TriggerConditionDefinition::SourceChosenXAtLeast { .. }
        | TriggerConditionDefinition::SourceManaSpentAtLeast { .. }
        | TriggerConditionDefinition::SourceWasCast
        | TriggerConditionDefinition::SourceWasEvoked
        | TriggerConditionDefinition::SourceProwlPaid
        | TriggerConditionDefinition::SourceWasWebSlung
        | TriggerConditionDefinition::SourceSpectaclePaid
        | TriggerConditionDefinition::SourceGiftPromised
        | TriggerConditionDefinition::SourceWasBargained
        | TriggerConditionDefinition::SourceCasualtyVariablePaid
        | TriggerConditionDefinition::SourceCasualtyPaid(_)
        | TriggerConditionDefinition::SourceOffspringPaid(_)
        | TriggerConditionDefinition::SourceWasKicked => Ok(true),
        TriggerConditionDefinition::SourceControlledSincePreviousUpkeep => {
            let ObjectReference::Live(source) = source else {
                return Ok(false);
            };
            Ok(query.echo_due(*source, controller))
        }
        TriggerConditionDefinition::NoPermanents { card_types } => {
            let battlefield = query
                .optional_location(ZoneKind::Battlefield, None)
                .ok_or(super::EngineFault::ZoneTriggerRegion)?;
            for object in query.objects_in(battlefield) {
                let Some(ObjectRole::Permanent(permanent)) =
                    query.object(*object).map(|object| &object.role)
                else {
                    continue;
                };
                if permanent.phased_out {
                    continue;
                }
                let current = query
                    .current_characteristics(*object)
                    .map_err(|_| super::EngineFault::Characteristics)?;
                if current
                    .type_line
                    .card_types
                    .iter()
                    .any(|card_type| card_types.contains(card_type))
                {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        TriggerConditionDefinition::AttachedObjectHasKeyword { keyword } => {
            let Some(attached) = super::query::attached_object_for_reference(query, source) else {
                return Ok(false);
            };
            if query.object(attached).is_none() {
                return Ok(false);
            }
            let current = query
                .current_characteristics_shared(attached)
                .map_err(|_| super::EngineFault::Characteristics)?;
            Ok(current.keywords.contains(keyword))
        }
        TriggerConditionDefinition::AttachedObjectIsTapped => {
            let Some(attached) = super::query::attached_object_for_reference(query, source) else {
                return Ok(false);
            };
            Ok(query.object(attached).is_some_and(|object| {
                matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.tapped)
            }))
        }
        TriggerConditionDefinition::SourceAttackedOrBlockedThisCombat => {
            let ObjectReference::Live(source) = source else {
                return Ok(false);
            };
            if query.object(*source).is_none() {
                return Ok(false);
            }
            let Some(combat) = query.active_flow().combat.as_ref() else {
                return Ok(false);
            };
            Ok(combat
                .attackers
                .iter()
                .any(|assignment| assignment.attacker == *source)
                || combat
                    .blockers
                    .iter()
                    .any(|assignment| assignment.blocker == *source))
        }
    }
}

pub(super) fn source_holds(condition: SourceTapCondition, permanent: &PermanentState) -> bool {
    !permanent.phased_out
        && match condition {
            SourceTapCondition::Any => true,
            SourceTapCondition::Tapped => permanent.tapped,
            SourceTapCondition::Untapped => !permanent.tapped,
        }
}
