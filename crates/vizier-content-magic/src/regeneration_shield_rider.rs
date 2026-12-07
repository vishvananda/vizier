//! Recognize the verified companion of a regeneration activation.

use vizier_rules::{Operation, Program, ProgramKind, ProposalKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, CounterKind, DefinitionCatalog,
    TriggerEventKind, TriggerSubject,
};

#[must_use]
pub fn linked<'a>(
    catalog: &'a DefinitionCatalog,
    producer: &AbilityDefinition,
) -> Option<(&'a AbilityDefinition, CounterKind)> {
    let child = catalog.ability(catalog.linked_ability_pair(producer.id)?)?;
    let rider = child_rider(catalog, child)?;
    if producer.kind != AbilityKind::Activated
        || !producer.targets.is_empty()
        || producer.mode_choice.is_some()
        || crate::rules_text::decode_regenerate(catalog, producer).is_err()
    {
        return None;
    }
    Some((child, rider))
}

#[must_use]
pub fn for_child(catalog: &DefinitionCatalog, child: &AbilityDefinition) -> Option<CounterKind> {
    let rider = child_rider(catalog, child)?;
    catalog
        .intrinsic_abilities(child.owner)?
        .iter()
        .any(|id| {
            catalog
                .ability(*id)
                .and_then(|producer| linked(catalog, producer))
                .is_some_and(|(expected, _)| child.id == expected.id)
        })
        .then_some(rider)
}

fn child_rider(catalog: &DefinitionCatalog, child: &AbilityDefinition) -> Option<CounterKind> {
    let trigger = child.trigger.as_ref()?;
    if !child
        .link
        .is_some_and(|link| link.role == AbilityLinkRole::Pair)
        || child.kind != AbilityKind::Triggered
        || !child.targets.is_empty()
        || child.resolution_payment.is_some()
        || child.resolution_object_choice.is_some()
        || trigger.event != TriggerEventKind::Reflexive
        || trigger.subject != TriggerSubject::Source
        || !trigger.additional_events.is_empty()
        || trigger.condition_program.is_some()
        || !trigger.captures.is_empty()
    {
        return None;
    }
    let program = catalog.program(child.programs.resolution?)?;
    counter_program(program)
}

fn counter_program(program: &Program) -> Option<CounterKind> {
    let [source] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ConstInt {
            out: counter,
            value,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let kind = CounterKind::from_runtime_tag(*value)?;
    (program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && source.value_type == ValueType::Target
        && matches!(
            kind,
            CounterKind::PlusOnePlusOne | CounterKind::MinusOneMinusOne
        )
        && inputs.as_slice() == [*source, *counter, *amount])
    .then_some(kind)
}
