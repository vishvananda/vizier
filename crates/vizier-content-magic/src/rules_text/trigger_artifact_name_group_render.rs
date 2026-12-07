use super::super::fragments::TokenBuilder;
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, DefinitionCatalog, TriggerControllerScope, TriggerEventKind, TriggerStep,
    TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let error =
        || RulesTextErrorKind::InvalidProgramShape("attached copy and artifact name-group win");
    let trigger = ability.trigger.as_ref().ok_or_else(error)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::AttachedObject
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || !ability.targets.is_empty()
    {
        return Err(error());
    }
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(error)?)
        .ok_or_else(error)?;
    let minimum = crate::artifact_name_group_program::minimum(program).ok_or_else(error)?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, create a token that's a copy of enchanted artifact. Then if you control ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(minimum)),
        style: NumberStyle::Word,
    }));
    output.text(" or more artifacts with the same name as one another, you win the game.");
    Ok(output.finish())
}
