//! Operands of the game, turn and control actions.
use vizier_rules::{ActionKind, AddedPhaseSet, MAXIMUM_BOUNDED_ITEMS, Register, TurnSkipPart};

use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, object_set_value,
    player_set_value, player_value,
};

pub(super) fn win(
    player: Register,
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::WinGame {
        player: player_value(registers, player.index)?,
    }));
    Ok(())
}

pub(super) fn exchange_control(
    objects: Register,
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::ExchangeControl {
            objects: object_set_value(registers, objects.index)?.to_vec(),
        },
    ));
    Ok(())
}

pub(super) fn pass_control(
    [objects, players]: [Register; 2],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let objects = object_set_value(registers, objects.index)?.to_vec();
    let players = player_set_value(registers, players.index)?.to_vec();
    if objects.len() != players.len() {
        return Err(EvaluationError::UnsupportedOperation(
            "a player for each permanent that passes",
        ));
    }
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::PassControl {
        objects,
        players,
    }));
    Ok(())
}

pub(super) fn skip(
    [player, part, count]: [Register; 3],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let part = int_value(registers, part.index)?;
    let part = TurnSkipPart::from_tag(part)
        .filter(|part| *part != TurnSkipPart::AllCombatPhasesThisTurn)
        .ok_or(EvaluationError::UnsupportedAction(ActionKind::SkipTurnPart))?;
    let count = int_value(registers, count.index)?;
    let count = u16::try_from(count)
        .ok()
        .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))
        .ok_or(EvaluationError::InvalidActionCount(count))?;
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::SkipTurnPart {
        player: player_value(registers, player.index)?,
        part,
        count,
    }));
    Ok(())
}

pub(super) fn add_phases(
    [phases, count]: [Register; 2],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let phases = AddedPhaseSet::from_tag(int_value(registers, phases.index)?).ok_or(
        EvaluationError::UnsupportedAction(ActionKind::AddTurnPhases),
    )?;
    let count = u32::try_from(int_value(registers, count.index)?.max(0)).unwrap_or(u32::MAX);
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::AddTurnPhases {
        phases,
        count,
    }));
    Ok(())
}
