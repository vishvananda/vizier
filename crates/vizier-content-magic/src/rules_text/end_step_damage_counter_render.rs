use vizier_rules::{Operation, QueryKind};

use super::fragments::TokenBuilder;
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    CounterKind, DefinitionCatalog, NumberExpr, SourceTapCondition, TriggerControllerScope,
    TriggerDefinition, TriggerEventKind, TriggerStep, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
    counter: CounterKind,
    amount: Option<&NumberExpr>,
    subject: Vec<RulesTextToken>,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::Source
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.intervening_condition.is_some()
        || trigger.object_filter.is_some()
        || counter != CounterKind::PlusOnePlusOne
        || amount != Some(&NumberExpr::Constant(1))
        || !condition_is_source_damage_to_opponent(catalog, trigger)?
    {
        return Ok(None);
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of each end step, if ");
    output.extend(subject);
    output.text(" dealt damage to an opponent this turn, put a +1/+1 counter on it.");
    Ok(Some(output.finish()))
}

fn condition_is_source_damage_to_opponent(
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
) -> Result<bool, RulesTextErrorKind> {
    let Some(condition) = trigger.condition_program else {
        return Ok(false);
    };
    let program = catalog
        .program(condition)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source-damage trigger condition program",
        ))?;
    Ok(program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectDealtDamageToOpponentThisTurn,
                inputs,
                ..
            } if inputs.len() == 2
        )
    }))
}
