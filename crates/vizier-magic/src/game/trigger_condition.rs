use vizier_content_magic::{
    AbilityDefinition, SourceTapCondition, TriggerConditionDefinition, TriggerDefinition,
};

#[path = "trigger_event_condition.rs"]
pub(super) mod event;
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
    retain_matching(state, queries, triggers, 0, |_| true)
}

/// Check just the selected observations, preserving their order relative
/// to each other and to the unaffected observations in this batch.
pub(super) fn retain_matching(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    triggers: &mut Vec<super::triggers::ObservedTrigger>,
    from: usize,
    applies: impl Fn(&super::triggers::ObservedTrigger) -> bool,
) -> Result<(), super::EngineFault> {
    let mut kept = from;
    for idx in from..triggers.len() {
        let observed = &triggers[idx];
        if !applies(observed) || trigger_holds(state, queries, observed)? {
            if kept != idx {
                triggers.swap(kept, idx);
            }
            kept += 1;
        }
    }
    triggers.truncate(kept);
    Ok(())
}

fn trigger_holds(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    observed: &super::triggers::ObservedTrigger,
) -> Result<bool, super::EngineFault> {
    let query = queries
        .for_flow(state, observed.address)
        .map_err(|_| super::EngineFault::InvalidInFlightCursor)?;
    Ok(matches!(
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
    )?)
}

impl super::MagicEngine {
    /// Tests the intervening "if" of each trigger of a block declaration or
    /// of an effect that blocks, which no event boundary observes (rule
    /// 603.4). The state does not yet record the blocks, so the compiler
    /// gives such a trigger no condition that reads them. One program runs
    /// for each observed trigger.
    pub(super) fn retain_declaration_triggers(
        &self,
        observed: &mut Vec<super::triggers::ObservedTrigger>,
    ) -> Result<(), super::EngineFault> {
        retain_intervening_triggers(&self.state, self.query_environment(), observed)
    }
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
    // An ability does not trigger after its source took the action that it
    // limits to once each turn (rule 603.2h).
    if !super::trigger_once_each_turn::uses_limit(ability)
        && super::trigger_once_each_turn::action_taken(query, source, controller, ability.id)
    {
        return Ok(false);
    }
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
    let of = |program| {
        program_holds(
            query, source, controller, trigger, captured, ability, program,
        )
    };
    // An intervening "if" beside an event condition is a second program.
    if let Some(TriggerConditionDefinition::Program(beside)) = trigger.intervening_condition
        && !of(beside)?
    {
        return Ok(false);
    }
    trigger.condition_program.map_or(Ok(true), of)
}

fn program_holds(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    controller: vizier_core::PlayerId,
    trigger: &TriggerDefinition,
    captured: &[crate::state::TypedValue],
    ability: vizier_content_magic::AbilityDefId,
    program: vizier_content_magic::ProgramId,
) -> Result<bool, super::EngineFault> {
    let (program, verification) = query
        .pack
        .verified_program(program)
        .ok_or(super::EngineFault::AbilityProgram)?;
    if program.kind == vizier_rules::ProgramKind::TriggerEventCondition {
        return event::tested_at_event(trigger);
    }
    let Some(parameters) = parameters::for_program(
        query, source, controller, trigger, program, captured, ability,
    )?
    else {
        return Ok(false);
    };
    super::condition_program::evaluate(query, program, verification, parameters)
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
        TriggerConditionDefinition::SourceImpending => {
            Ok(query.reference_object(source).is_some_and(|object| {
                object
                    .representation
                    .card_like()
                    .is_some_and(|card| card.face.cast_method == Some(super::impending::IMPENDING_CAST))
                    && object
                        .counters
                        .get(&super::TIME_COUNTER)
                        .is_some_and(|count| count.get() > 0)
            }))
        }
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
        // A program condition is tested with the values of its event.
        TriggerConditionDefinition::Program(_)
        | TriggerConditionDefinition::SourceChosenXAtLeast { .. }
        | TriggerConditionDefinition::SourceManaSpentAtLeast { .. }
        | TriggerConditionDefinition::SourceWasCast
        // Fixed when the spell was cast; checked at observation (603.4).
        | TriggerConditionDefinition::CastFact(_)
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
