use super::super::decode::ProgramDecoder;
use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerStep,
};
use vizier_rules::{Operation, Program, ProgramKind, QueryKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = super::trigger(ability)?;
    let condition = trigger
        .condition_program
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source-controller no-attack condition program",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.intervening_condition.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || !ability.targets.is_empty()
        || !is_source_controller_did_not_attack(condition)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "end-step source-controller no-attack sacrifice trigger",
        ));
    }
    ProgramDecoder::new(resolution_program(catalog, ability)?)?.sacrificed_target()?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your end step, if you didn't attack with a creature this turn, sacrifice ");
    output.extend(super::super::fragments::object_subject(
        catalog, face, false,
    ));
    output.text(".");
    Ok(output.finish())
}

fn is_source_controller_did_not_attack(program: &Program) -> bool {
    let [controller] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::Query {
            out: attacked,
            kind: QueryKind::PlayerAttackedThisTurn,
            inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::TriggerCondition
        && program.captures.is_empty()
        && program.parameters.len() == 1
        && controller.value_type == ValueType::Player
        && attacked.value_type == ValueType::Bool
        && inputs.as_slice() == [*controller]
        && condition == attacked
        && matches!(then_operations.as_slice(), [Operation::Fail { .. }])
        && else_operations.is_empty()
        && program.required_capabilities.len() == 1
        && program
            .required_capabilities
            .contains(&vizier_rules::Capability::StateQuery)
}

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source-sacrifice resolution program",
        ))
}
