use super::{RulesTextErrorKind, RulesTextToken, TokenBuilder};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerControllerScope, TriggerEventKind,
    TriggerStep, TriggerSubject,
};
use vizier_rules::{Operation, ProposalKind, QueryKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached end-step conditional damage");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.controller_scope != TriggerControllerScope::AttachedController
        || trigger.intervening_condition.is_some()
        || ability.programs.condition.is_some()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [player, subject] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: attacked,
            kind: QueryKind::ObjectAttackedThisTurn,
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
        return Err(invalid());
    };
    let [
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: damage_inputs,
        },
    ] = else_operations.as_slice()
    else {
        return Err(invalid());
    };
    if player.value_type != ValueType::Player
        || subject.value_type != ValueType::Object
        || attacked.value_type != ValueType::Bool
        || amount.value_type != ValueType::Int
        || inputs.as_slice() != [*subject]
        || condition != attacked
        || !then_operations.is_empty()
        || damage_inputs.as_slice() != [*player, *amount]
        || *value <= 0
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of the end step of ");
    output.extend(crate::rules_text::fragments::attached_subject(
        catalog, face, false,
    )?);
    output.text("'s controller, ");
    output.extend(crate::rules_text::fragments::object_subject(
        catalog, face, false,
    ));
    output.text(" deals ");
    output.token(crate::rules_text::trigger_render::number(
        crate::NumberExpr::Constant(*value),
    ));
    output.text(" damage to that player unless that creature attacked this turn.");
    Ok(output.finish())
}
