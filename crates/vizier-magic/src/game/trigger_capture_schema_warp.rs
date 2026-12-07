//! The warp producer schedules only its exact permanent, with no extra captures.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog, TriggerEventKind, TriggerStep,
};
use vizier_rules::{ActionKind, Operation, ValueType};

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[crate::state::TypedValue],
) -> bool {
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    let Some(producer) = catalog
        .linked_ability_with_role(
            ability.id,
            vizier_content_magic::AbilityLinkRole::LinkedReference,
        )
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
    let [source] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::WarpExileSource,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    values.is_empty()
        && source.value_type == ValueType::Target
        && inputs == &[*source]
        && program.captures.is_empty()
        && program.kind == vizier_rules::ProgramKind::TriggerResolution
        && producer.kind == AbilityKind::Activated
        && producer.activation.is_some()
        && producer.active_zones.zones.contains(&AbilityZone::Hand)
        && catalog.linked_ability_pair(producer.id) == Some(ability.id)
        && trigger.event == TriggerEventKind::StepOrPhase
        && trigger.step == Some(TriggerStep::End)
        && trigger.captures.is_empty()
        && trigger.additional_events.is_empty()
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
}
