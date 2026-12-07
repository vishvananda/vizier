//! Persist only the captures consumed by the continuous program, not VM scratch.
use super::super::{EvaluationError, ProgramEffect, RegisterFile, RuntimeQueries, RuntimeValue};
use super::{ability_value, duration_value, program_captures};
use std::collections::{BTreeMap, BTreeSet};
use vizier_rules::{ActionKind, Register};
fn evaluate(
    kind: ActionKind,
    queries: &dyn RuntimeQueries,
    inputs: &[Register],
    registers: &RegisterFile,
    captures: &BTreeMap<u16, RuntimeValue>,
    invalid: &BTreeSet<u16>,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [ability, duration] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    let ability = ability_value(registers, ability.index)?;
    let required = queries.continuous_capture_tags(ability);
    if invalid
        .iter()
        .any(|tag| required.as_ref().is_none_or(|tags| tags.contains(tag)))
    {
        return Ok(());
    }
    let selected = captures
        .iter()
        .filter(|(tag, _)| required.as_ref().is_none_or(|tags| tags.contains(tag)))
        .map(|(tag, value)| (*tag, value.clone()))
        .collect();
    let duration = duration_value(registers, duration.index)?;
    let captures = program_captures(&selected)?;
    if kind == ActionKind::AttachmentContinuousEffect {
        effects.push(ProgramEffect::AttachmentContinuousEffect {
            resolution: None,
            ability,
            duration,
            captures,
        });
    } else {
        effects.push(ProgramEffect::CreateContinuousEffect {
            resolution: None,
            ability,
            duration,
            captures,
        });
    }
    Ok(())
}

pub(in crate::game::evaluator) fn dispatch(
    queries: &dyn RuntimeQueries,
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    state: &super::super::EvaluationState,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if matches!(
        kind,
        ActionKind::CreateContinuousEffect | ActionKind::AttachmentContinuousEffect
    ) {
        evaluate(
            kind,
            queries,
            inputs,
            registers,
            &state.captures,
            &state.invalid_captures,
            effects,
        )
    } else {
        super::evaluate(
            kind,
            inputs,
            registers,
            &state.captures,
            &state.invalid_captures,
            item_bound,
            effects,
        )
    }
}
