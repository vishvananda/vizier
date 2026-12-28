use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Register};

use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, object_set_value,
    player_value, subtype_value,
};
use crate::state::ObjectReference;

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let (player, amount, subtype, chosen) = match inputs {
        [player, amount, subtype] => (player, amount, subtype, None),
        [player, amount, subtype, chosen] => (player, amount, subtype, Some(chosen)),
        [] | [_] | [_, _] | [_, _, _, _, ..] => {
            return Err(EvaluationError::UnsupportedAction(ActionKind::Amass));
        }
    };
    let chosen = match chosen {
        None => None,
        Some(chosen) => match object_set_value(registers, chosen.index)? {
            [] => None,
            [ObjectReference::Live(army)] => Some(*army),
            [ObjectReference::LastKnown(_)] | [_, _, ..] => {
                return Err(EvaluationError::UnsupportedAction(ActionKind::Amass));
            }
        },
    };
    let amount = u16::try_from(int_value(registers, amount.index)?)
        .ok()
        .filter(|amount| *amount <= MAXIMUM_BOUNDED_ITEMS)
        .ok_or(EvaluationError::UnsupportedAction(ActionKind::Amass))?;
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Amass {
        controller: player_value(registers, player.index)?,
        amount,
        subtype: subtype_value(registers, subtype.index)?.to_owned(),
        chosen,
    }));
    Ok(())
}
