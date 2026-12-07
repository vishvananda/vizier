//! The copy producer locks exactly one token for its linked delayed exile.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, DefinitionCatalog, GrantedKeyword,
    TriggerEventKind, TriggerStep,
};
use vizier_rules::{Operation, ScheduleBoundaryKind, ScheduleStep};

/// An entry-copy exception adds a triggered ability to a permanent's
/// copiable text. Its upkeep uses the ordinary public step-trigger captures.
pub(super) fn entry_recopy(ability: &AbilityDefinition, catalog: &DefinitionCatalog) -> bool {
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    trigger.event == TriggerEventKind::StepOrPhase
        && trigger.step == Some(TriggerStep::Upkeep)
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty()
        && catalog
            .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
            .filter(|&entry| catalog.linked_ability_pair(entry) == Some(ability.id))
            .and_then(|entry| catalog.ability(entry))
            .and_then(|entry| entry.programs.replacement)
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                matches!(
                    vizier_content_magic::decode_static_operation(program),
                    Ok(vizier_content_magic::StaticOperation::EntersAsCopy {
                        retain_companion_ability: true,
                        ..
                    })
                )
            })
}

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    let Some(link) = ability.link else {
        return false;
    };
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    let boundary = match trigger.step {
        Some(TriggerStep::EndOfCombat) => ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat),
        Some(TriggerStep::End) => ScheduleBoundaryKind::any(ScheduleStep::End),
        Some(
            TriggerStep::Upkeep
            | TriggerStep::Draw
            | TriggerStep::BeginningOfCombat
            | TriggerStep::DeclareBlockers
            | TriggerStep::FirstMainPhase
            | TriggerStep::SecondMainPhase
            | TriggerStep::Cleanup,
        )
        | None => return false,
    };
    if link.role != AbilityLinkRole::Pair
        || ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.captures.is_empty()
        || !trigger.additional_events.is_empty()
        || !matches!(values, [TypedValue::Object(_)])
    {
        return false;
    }
    let Some(caller) = catalog
        .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    if caller.owner != ability.owner
        || caller.link.map(|link| link.group) != Some(link.group)
        || catalog.linked_ability_pair(caller.id) != Some(ability.id)
    {
        return false;
    }
    let Some(program) = caller
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    let [
        Operation::ConstInt { value: tag, .. },
        Operation::ConstBool { value: removed, .. },
        ..,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let Some(keyword) = GrantedKeyword::from_runtime_tag(*tag) else {
        return false;
    };
    let kind = match caller.kind {
        AbilityKind::Activated => vizier_rules::ProgramKind::Resolution,
        AbilityKind::Triggered => vizier_rules::ProgramKind::TriggerResolution,
        AbilityKind::Spell | AbilityKind::Static => return false,
    };
    *program
        == vizier_content_magic::token_copy_program::program(
            keyword.runtime_tag(),
            *removed,
            boundary,
            kind,
        )
}
