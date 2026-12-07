//! Render the typed original-werewolf upkeep condition and shared transform action.
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, SourceTapCondition,
    TriggerConditionDefinition, TriggerControllerScope, TriggerEventKind, TriggerStep,
    TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProgramKind, Register, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("upkeep previous-turn spells transform");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.additional_events.is_empty()
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::Source
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.object_filter.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let source = Register::new(0, ValueType::Target);
    if program.kind != ProgramKind::TriggerResolution
        || program.parameters != [source]
        || program.operations
            != [
                Operation::ApplyAction {
                    kind: ActionKind::TransformObject,
                    inputs: vec![source],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ]
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text(match trigger.intervening_condition {
        Some(TriggerConditionDefinition::NoSpellsCastLastTurn) =>
            "At the beginning of each upkeep, if no spells were cast last turn, transform this creature.",
        Some(TriggerConditionDefinition::PlayerCastTwoOrMoreSpellsLastTurn) =>
            "At the beginning of each upkeep, if a player cast two or more spells last turn, transform this creature.",
        _ => return Err(invalid()),
    });
    Ok(output.finish())
}
