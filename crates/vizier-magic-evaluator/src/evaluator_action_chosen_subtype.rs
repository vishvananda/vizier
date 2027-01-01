//! Bind the creator, number, color and optional size of a subtype selection.

use vizier_content_magic::{ColorSet, ManaColor};
use vizier_rules::{ActionKind, Register};

use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, object_value,
    player_value,
};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let invalid = || EvaluationError::UnsupportedAction(ActionKind::CreateTokensByChosenSubtype);
    let [object, player, count, color, tail @ ..] = inputs else {
        return Err(invalid());
    };
    let size = match tail {
        [] => None,
        [value] => Some(int_value(registers, value.index)?),
        [_, _, ..] => return Err(invalid()),
    };
    // ObjectChosenColor returns the colorless kind when no color was
    // recorded. Only a recorded color satisfies ValueChosen(Color).
    let tag = int_value(registers, color.index)?;
    if tag == ManaColor::Colorless as i64 {
        return Ok(());
    }
    let color = ManaColor::ALL
        .into_iter()
        .find(|color| *color as i64 == tag)
        .ok_or_else(invalid)?;
    let mut colors = ColorSet::default();
    colors.insert(color);
    let count = int_value(registers, count.index)?;
    let count = u16::try_from(count.max(0))
        .ok()
        .filter(|count| *count <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        .ok_or(EvaluationError::InvalidTokenCount(count))?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::CreateTokensByChosenSubtype {
            object: object_value(registers, object.index)?.clone(),
            controller: player_value(registers, player.index)?,
            count,
            colors,
            size,
        },
    ));
    Ok(())
}
