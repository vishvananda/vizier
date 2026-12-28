use super::{
    ActionKind, EvaluationError, ProgramEffect, Register, RegisterFile, RuntimeValue,
    ability_value, duration_value, program_captures, target_value,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    captures: &BTreeMap<u16, RuntimeValue>,
    invalid_captures: &BTreeSet<u16>,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    // A fourth operand is the index of the second payload.
    let (ability, subject, duration, second) = match inputs {
        [ability, subject, duration] => (ability, subject, duration, false),
        [ability, subject, duration, _] => (ability, subject, duration, true),
        _ => {
            return Err(EvaluationError::UnsupportedAction(
                ActionKind::CreateDelayedTriggeredAbility,
            ));
        }
    };
    // A creation can follow a choice or a move whose object set the program
    // still holds. A created ability cannot take a set, so it is not offered.
    let captures: BTreeMap<u16, RuntimeValue> = captures
        .iter()
        .filter(|(_, value)| value.value_type() != vizier_rules::ValueType::ObjectSet)
        .map(|(tag, value)| (*tag, value.clone()))
        .collect();
    if invalid_captures.is_empty() {
        effects.push(ProgramEffect::CreateDelayedTriggeredAbility {
            ability: ability_value(registers, ability.index)?,
            second,
            subject: target_value(registers, subject.index)?.clone(),
            duration: duration_value(registers, duration.index)?,
            captures: program_captures(&captures)?,
        });
    }
    Ok(())
}
