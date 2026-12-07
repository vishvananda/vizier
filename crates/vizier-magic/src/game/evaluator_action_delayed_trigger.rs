use super::{
    ActionKind, EvaluationError, ProgramEffect, Register, RegisterFile, RuntimeValue,
    ability_value, duration_value, program_captures, target_value,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    captures: &BTreeMap<u16, RuntimeValue>,
    invalid_captures: &BTreeSet<u16>,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [ability, subject, duration] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    if invalid_captures.is_empty() {
        effects.push(ProgramEffect::CreateDelayedTriggeredAbility {
            next_spell: kind == ActionKind::DeferSpellAbility,
            ability: ability_value(registers, ability.index)?,
            subject: target_value(registers, subject.index)?.clone(),
            duration: duration_value(registers, duration.index)?,
            captures: program_captures(captures)?,
        });
    }
    Ok(())
}
