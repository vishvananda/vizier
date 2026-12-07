//! The typed producer and payload of a one-shot linked-exile return.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, AbilityTrait, DefinitionCatalog,
    TriggerEventKind, TriggerStep,
};
use vizier_rules::{
    ActionKind, LinkedExileProcedureKind, Operation, Program, ProgramKind, ScheduleStep, ValueType,
};

/// Recognize the complete pinned pair before admitting its historical object input.
#[must_use]
pub fn is_delayed_linked_exile_return(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> bool {
    if ability.kind != AbilityKind::Triggered
        || !ability.targets.is_empty()
        || !ability
            .link
            .is_some_and(|link| link.role == AbilityLinkRole::Pair)
        || !ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::StepOrPhase
                && trigger.step == Some(TriggerStep::from(ScheduleStep::End))
                && trigger.additional_events.is_empty()
                && trigger.captures.is_empty()
        })
    {
        return false;
    }
    let Some(producer) = catalog
        .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    producer.owner == ability.owner
        && producer.kind == AbilityKind::Activated
        && producer.targets.is_empty()
        && producer.traits.contains(&AbilityTrait::UsesAttachedObject)
        && producer
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                program.kind == ProgramKind::Resolution
                    && procedure(program, LinkedExileProcedureKind::ReturnAtNextEndStep)
            })
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                program.kind == ProgramKind::TriggerResolution
                    && procedure(program, LinkedExileProcedureKind::ReturnDelayedGroup)
            })
}

fn procedure(program: &Program, expected: LinkedExileProcedureKind) -> bool {
    let [subject] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ConstInt { out: mode, value },
        Operation::ApplyAction {
            kind: ActionKind::ManageLinkedExile,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.captures.is_empty()
        && subject.value_type == ValueType::Target
        && mode.value_type == ValueType::Int
        && mode.index != subject.index
        && *value == i64::from(expected.tag())
        && inputs.as_slice() == [*subject, *mode]
}
