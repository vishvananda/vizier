//! Conditional flash's delayed sacrifice retains its exact source and no additional captures.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, AbilityZone, DefinitionCatalog,
    TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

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
    let [source] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::SacrificeObject,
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
        && catalog
            .registries
            .mechanics
            .id_for("casting.flash_cleanup_sacrifice")
            == Some(producer.mechanic)
        && producer
            .programs
            .continuous
            .iter()
            .filter_map(|id| catalog.program(*id))
            .any(|program| {
                vizier_content_magic::decode_static_restriction(program)
                    == Ok(vizier_content_magic::StaticRestriction::FlashWithCleanupSacrifice)
            })
        && producer.kind == AbilityKind::Static
        && producer.active_zones.zones.contains(&AbilityZone::Hand)
        && producer.activation.is_none()
        && producer.owner == ability.owner
        && catalog.linked_ability_pair(producer.id) == Some(ability.id)
        && ability.kind == AbilityKind::Triggered
        && ability
            .link
            .is_some_and(|link| link.role == AbilityLinkRole::Pair)
        && program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && source.value_type == ValueType::Target
        && inputs.as_slice() == [*source]
        && trigger.event == TriggerEventKind::StepOrPhase
        && trigger.step == Some(TriggerStep::Cleanup)
        && trigger.controller_scope == TriggerControllerScope::Any
        && trigger.subject == TriggerSubject::Any
        && trigger.captures.is_empty()
        && trigger.additional_events.is_empty()
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
}
