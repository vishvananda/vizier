//! Typed attachment-entry tail on the shared relocation action.
use super::{
    ActionKind, EvaluationError, ProgramEffect, Register, RegisterFile, ability_value, bool_value,
    int_value, object_set_value, object_value, player_value, region_value, target_value,
};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let kind = ActionKind::RelocateObject;
    let [
        target,
        destination,
        controller,
        ability,
        ordinal,
        grant,
        exile,
        source,
        chosen,
        player,
    ] = inputs
    else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    if bool_value(registers, grant.index)? || bool_value(registers, exile.index)? {
        return Err(EvaluationError::UnsupportedAction(kind));
    }
    effects.push(ProgramEffect::CoreAction(
        super::super::CoreActionEffect::RelocateWithAttachmentChoice {
            source: object_value(registers, source.index)?.clone(),
            chosen: object_set_value(registers, chosen.index)?.to_vec(),
            player: player_value(registers, player.index)?,
            ordinal: u32::try_from(int_value(registers, ordinal.index)?)
                .map_err(|_| EvaluationError::UnsupportedAction(kind))?,
            target: target_value(registers, target.index)?.clone(),
            destination: region_value(registers, destination.index)?,
            controller: player_value(registers, controller.index)?,
            ability: ability_value(registers, ability.index)?,
        },
    ));
    Ok(())
}
