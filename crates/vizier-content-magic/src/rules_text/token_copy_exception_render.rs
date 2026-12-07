//! Source-blind self-copy trigger rendering checks exceptions and its delayed exile.
use super::super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, GrantedKeyword,
    TriggerControllerScope, TriggerEventKind, TriggerStep,
};
use vizier_rules::{Operation, ScheduleBoundaryKind, ScheduleStep};
pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("self-copy keyword exception and delayed exile");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::BeginningOfCombat)
        || trigger.controller_scope != TriggerControllerScope::SourceController
    {
        return Err(invalid());
    }
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    let [
        Operation::ConstInt { value: tag, .. },
        Operation::ConstBool { value: true, .. },
        ..,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let keyword = GrantedKeyword::from_runtime_tag(*tag).ok_or_else(invalid)?;
    let boundary = ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat);
    if *program
        != crate::token_copy_program::program(
            keyword.runtime_tag(),
            true,
            boundary,
            vizier_rules::ProgramKind::TriggerResolution,
        )
    {
        return Err(invalid());
    }
    let (payload, _) =
        super::super::schedule_payload::linked_payload(catalog, ability, Some(boundary))
            .ok_or_else(invalid)?;
    if !matches!(
        payload.action,
        super::super::schedule_payload::PayloadAction::Exile
    ) {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(format!(
        "At the beginning of combat on your turn, create a token that's a copy of this creature, except it has {} and loses soulbond. Exile it at end of combat.",
        keyword.oracle_name().to_lowercase()
    ))])
}
