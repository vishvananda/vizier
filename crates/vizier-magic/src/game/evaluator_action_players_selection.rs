//! Decode the operands of a choice by several players without changing state.
use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, object_set_value,
    player_value,
};
use crate::state::{ObjectReference, PlayersObjectSelectionInstruction};
use vizier_rules::{ActionKind, ChoosingPlayers, Register};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    maximum_candidates: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let unsupported = EvaluationError::UnsupportedAction(ActionKind::PlayersObjectSelection);
    let [
        player,
        choosers,
        objects,
        minimum,
        maximum,
        hands,
        descriptions @ ..,
    ] = inputs
    else {
        return Err(unsupported);
    };
    let bound = |register: &Register| -> Result<u16, EvaluationError> {
        u16::try_from(int_value(registers, register.index)?)
            .ok()
            .filter(|bound| *bound <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            .ok_or(EvaluationError::UnsupportedAction(
                ActionKind::PlayersObjectSelection,
            ))
    };
    let (minimum, maximum) = (bound(minimum)?, bound(maximum)?);
    let objects = object_set_value(registers, objects.index)?;
    if minimum > maximum || objects.len() > usize::from(maximum_candidates) {
        return Err(unsupported);
    }
    let live = |objects: &[ObjectReference]| {
        objects
            .iter()
            .map(|object| match object {
                ObjectReference::Live(id) => Some(*id),
                ObjectReference::LastKnown(_) => None,
            })
            .collect::<Option<Vec<_>>>()
    };
    let candidates = live(objects).ok_or(EvaluationError::UnsupportedAction(
        ActionKind::PlayersObjectSelection,
    ))?;
    let descriptions = descriptions
        .iter()
        .map(|register| {
            live(object_set_value(registers, register.index)?).ok_or(
                EvaluationError::UnsupportedAction(ActionKind::PlayersObjectSelection),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let choosers = ChoosingPlayers::from_operand(int_value(registers, choosers.index)?).ok_or(
        EvaluationError::UnsupportedAction(ActionKind::PlayersObjectSelection),
    )?;
    let hands = match int_value(registers, hands.index)? {
        0 => false,
        1 => true,
        _ => {
            return Err(EvaluationError::UnsupportedAction(
                ActionKind::PlayersObjectSelection,
            ));
        }
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::PlayersObjectSelection(PlayersObjectSelectionInstruction {
            player: player_value(registers, player.index)?,
            choosers,
            candidates,
            minimum,
            maximum,
            hands,
            answers: Vec::new(),
            descriptions,
        }),
    ));
    Ok(())
}
