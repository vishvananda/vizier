//! The native Unearth producer schedules its returned source without captures.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, AbilityZone, ActivationTiming,
    DefinitionCatalog, TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::{
    ActionKind, Operation, Program, ProgramKind, ProposalKind, RegionKind, ValueType,
};

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    let Some(producer) = catalog
        .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    values.is_empty()
        && ability.kind == AbilityKind::Triggered
        && ability.active_zones.zones == [AbilityZone::Battlefield]
        && ability.link.is_some_and(|link| {
            link.role == AbilityLinkRole::Pair
                && producer.link.is_some_and(|producer_link| {
                    producer_link.role == AbilityLinkRole::LinkedReference
                        && producer_link.group == link.group
                })
        })
        && producer.owner == ability.owner
        && catalog.linked_ability_pair(producer.id) == Some(ability.id)
        && trigger.event == TriggerEventKind::StepOrPhase
        && trigger.step == Some(TriggerStep::End)
        && trigger.controller_scope == TriggerControllerScope::Any
        && trigger.subject == TriggerSubject::Any
        && trigger.captures.is_empty()
        && trigger.additional_events.is_empty()
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && producer.kind == AbilityKind::Activated
        && producer.active_zones.zones == [AbilityZone::Graveyard]
        && producer.activation.as_ref().is_some_and(|activation| {
            activation.timing == ActivationTiming::Sorcery && !activation.taps_source
        })
        && producer
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(primary)
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(payload)
}

fn primary(program: &Program) -> bool {
    let [source, controller, ability] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ResolveRegion {
            out: battlefield,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ApplyAction {
            kind: ActionKind::Unearth,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::Resolution
        && program.captures.is_empty()
        && source.value_type == ValueType::Target
        && controller.value_type == ValueType::Player
        && ability.value_type == ValueType::Ability
        && battlefield.value_type == ValueType::Region
        && inputs.as_slice() == [*source, *battlefield, *controller, *ability]
        && distinct(&[
            source.index,
            controller.index,
            ability.index,
            battlefield.index,
        ])
}

fn payload(program: &Program) -> bool {
    let [source, controller] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ResolveRegion {
            out: exile,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && source.value_type == ValueType::Target
        && controller.value_type == ValueType::Player
        && exile.value_type == ValueType::Region
        && inputs.as_slice() == [*source, *exile, *controller]
        && distinct(&[source.index, controller.index, exile.index])
}

fn distinct(values: &[u16]) -> bool {
    values
        .iter()
        .enumerate()
        .all(|(index, value)| !values[..index].contains(value))
}
