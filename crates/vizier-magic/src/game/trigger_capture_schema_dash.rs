//! Dash creates its exact-source delayed trigger during permanent entry.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, AbilityZone, DefinitionCatalog,
    TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, QueryKind, RegionKind, ValueType};

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[crate::state::TypedValue],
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
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    let [source, controller] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::Query {
            out: owner,
            kind: QueryKind::Owner,
            inputs: owner_inputs,
        },
        Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(region_owner),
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
    values.is_empty()
        && catalog.registries.mechanics.id_for("dash") == Some(producer.mechanic)
        && producer.kind == AbilityKind::Activated
        && producer.active_zones.zones == [AbilityZone::Hand]
        && producer.activation.is_some()
        && producer.owner == ability.owner
        && catalog.linked_ability_pair(producer.id) == Some(ability.id)
        && ability.kind == AbilityKind::Triggered
        && ability
            .link
            .is_some_and(|link| link.role == AbilityLinkRole::Pair)
        && program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && source.value_type == ValueType::Target
        && controller.value_type == ValueType::Player
        && owner.value_type == ValueType::Player
        && hand.value_type == ValueType::Region
        && owner == region_owner
        && owner_inputs.as_slice() == [*source]
        && inputs.as_slice() == [*source, *hand, *controller]
        && trigger.event == TriggerEventKind::StepOrPhase
        && trigger.step == Some(TriggerStep::End)
        && trigger.controller_scope == TriggerControllerScope::Any
        && trigger.subject == TriggerSubject::Any
        && trigger.captures.is_empty()
        && trigger.additional_events.is_empty()
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
}
