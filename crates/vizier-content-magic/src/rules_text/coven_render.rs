//! Decode coven from its distinct-power query and typed branch.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};
use vizier_rules::{
    IntegerComparison, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("coven distinct-power guard")
}

fn guard(ops: &[Operation]) -> Option<(Register, &[Operation], &[Operation])> {
    let [
        Operation::Query {
            out: count,
            kind: QueryKind::ControlledCreatureDistinctPowerCount,
            inputs,
        },
        Operation::ConstInt {
            out: minimum,
            value: 3,
        },
        Operation::CompareInt {
            out: holds,
            left,
            right,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
    ] = ops
    else {
        return None;
    };
    let [player] = inputs.as_slice() else {
        return None;
    };
    (player.value_type == ValueType::Player
        && count.value_type == ValueType::Int
        && minimum.value_type == ValueType::Int
        && holds.value_type == ValueType::Bool
        && count == left
        && minimum == right
        && holds == condition)
        .then_some((*player, then_operations, else_operations))
}

pub(super) fn unguard_draw(program: &Program) -> Option<Program> {
    let start = program.operations.len().checked_sub(5)?;
    let (player, draw, otherwise) = guard(&program.operations[start..start + 4])?;
    if !otherwise.is_empty() || program.operations.last() != Some(&Operation::Return) {
        return None;
    }
    let [
        _,
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Draw,
            inputs,
        },
    ] = draw
    else {
        return None;
    };
    if inputs.first() != Some(&player) {
        return None;
    }
    let mut ordinary = program.clone();
    ordinary.operations.truncate(start);
    ordinary.operations.extend_from_slice(draw);
    ordinary.operations.push(Operation::Return);
    super::render::spell_cantrip_render::split_trailing_controller_draw(&ordinary)?;
    Some(ordinary)
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = trigger
        .condition_program
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [source, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let (player, yes, no) =
        guard(&program.operations[..program.operations.len().saturating_sub(1)])
            .ok_or_else(invalid)?;
    if program.kind != ProgramKind::TriggerCondition
        || player != *controller
        || controller.value_type != ValueType::Player
        || source.value_type != ValueType::Object
        || !yes.is_empty()
        || !matches!(no, [Operation::Fail { .. }])
        || program.operations.last() != Some(&Operation::Return)
    {
        return Err(invalid());
    }
    let mut ordinary = ability.clone();
    ordinary
        .trigger
        .as_mut()
        .ok_or_else(invalid)?
        .condition_program = None;
    let mut tokens = super::continuous_render::render_grant_keyword(catalog, face, &ordinary)
        .or_else(|_| super::trigger_render::render_simple_trigger(catalog, face, &ordinary))?;
    let comma = tokens
        .iter_mut()
        .find_map(|token| match token {
            RulesTextToken::Text(text) if text.contains(", ") => Some(text),
            _ => None,
        })
        .ok_or_else(invalid)?;
    *comma = comma.replacen(
        ", ",
        ", if you control three or more creatures with different powers, ",
        1,
    );
    tokens.insert(0, RulesTextToken::Text("Coven — ".to_owned()));
    Ok(tokens)
}
