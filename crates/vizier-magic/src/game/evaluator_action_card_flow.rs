//! Typed actions that draw, discard, sacrifice and reorder cards a player
//! chooses. Each one suspends for its own decision before the spell resolves.

use vizier_rules::{ActionKind, Register, ResourceSequenceKind};

use super::super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, player_set_value,
    player_value, target_set_value, target_value,
};

pub(super) fn evaluate_connive(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [creature, player, count] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Connive));
    };
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Connive {
        creature: target_value(registers, creature.index)?.clone(),
        player: player_value(registers, player.index)?,
        count: int_value(registers, count.index)?,
    }));
    Ok(())
}

pub(super) fn evaluate_may_phase_out_targets(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [targets] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::SubsetPhaseOut,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::SubsetPhaseOut {
            targets: target_set_value(registers, targets.index)?.to_vec(),
        },
    ));
    Ok(())
}

pub(super) fn evaluate_phase_out_controlled(
    inputs: &[Register],
    registers: &RegisterFile,
    maximum: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::PhaseOutControlledPermanents,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::PhaseOutControlledPermanents {
            player: player_value(registers, player.index)?,
            maximum,
        },
    ));
    Ok(())
}

pub(super) fn evaluate_draw_then_discard_chosen(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, draw_count, discard_count, only_drawn] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::DrawThenDiscardChosen,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::DrawThenDiscardChosen {
            player: player_value(registers, player.index)?,
            draw_count: int_value(registers, draw_count.index)?,
            discard_count: int_value(registers, discard_count.index)?,
            only_if_drawn: super::super::bool_value(registers, only_drawn.index)?,
        },
    ));
    Ok(())
}

pub(super) fn evaluate_draw_then_put_chosen_on_library(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, draw_count, put_count] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::LibraryTopChoiceAfterDraw,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::LibraryTopChoiceAfterDraw {
            player: player_value(registers, player.index)?,
            draw_count: int_value(registers, draw_count.index)?,
            put_count: int_value(registers, put_count.index)?,
        },
    ));
    Ok(())
}

pub(super) fn evaluate_lose_life_discard_and_sacrifice_fraction(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [players, divisor] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::LoseLifeDiscardAndSacrificeFraction,
        ));
    };
    let players = player_set_value(registers, players.index)?;
    if players.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: players.len(),
            maximum: item_bound,
        });
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::LoseLifeDiscardAndSacrificeFraction {
            players: players.to_vec(),
            divisor: int_value(registers, divisor.index)?,
        },
    ));
    Ok(())
}

pub(super) fn evaluate_each_player_resource_sequence(
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [players, mode, parameter, controller] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::EachPlayerResourceSequence,
        ));
    };
    let players = player_set_value(registers, players.index)?;
    if players.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: players.len(),
            maximum: item_bound,
        });
    }
    let parameter = int_value(registers, parameter.index)?;
    let controller = player_value(registers, controller.index)?;
    let sequence =
        ResourceSequenceKind::from_operands(int_value(registers, mode.index)?, parameter).ok_or(
            EvaluationError::UnsupportedAction(ActionKind::EachPlayerResourceSequence),
        )?;
    let effect = match sequence {
        ResourceSequenceKind::FractionalLoss { divisor } => {
            CoreActionEffect::LoseLifeDiscardAndSacrificeFraction {
                players: players.to_vec(),
                divisor,
            }
        }
        ResourceSequenceKind::OptionalDiscardThenDamage { maximum } => {
            CoreActionEffect::EachPlayerMayDiscardUpToThenDamage {
                players: players.to_vec(),
                maximum,
                controller,
            }
        }
        ResourceSequenceKind::CoordinatedTapAndLandDestruction => {
            CoreActionEffect::CoordinatedLandSelection {
                players: players.to_vec(),
                controller,
            }
        }
        ResourceSequenceKind::EachPlayerMayPutPermanentFromHand => {
            CoreActionEffect::EachPlayerMayPutPermanentFromHand {
                players: players.to_vec(),
                controller,
            }
        }
        ResourceSequenceKind::OptionalTopCardAnte { life_total } => {
            CoreActionEffect::OptionalTopCardAnte {
                players: players.to_vec(),
                life_total,
            }
        }
    };
    effects.push(ProgramEffect::CoreAction(effect));
    Ok(())
}
