//! Route typed actions that change player state to their canonical owner.
#[path = "evaluator_action_life_drain.rs"]
pub mod life_drain;
#[path = "evaluator_action_waterbend.rs"]
mod waterbend;
use super::{ActionKind, EvaluationError, ProgramEffect, Register, RegisterFile};
use crate::payloads::PlanarAct;
use crate::payloads::PlanarDeckAct;

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    match kind {
        ActionKind::TakeExclusiveDesignation => Some(crate::payloads::evaluate_initiative_action(
            inputs, registers, effects,
        )),
        ActionKind::DrainOpponentLife => Some(life_drain::evaluate(inputs, registers, effects)),
        ActionKind::WaterbendOrDiscard => Some(waterbend::evaluate(inputs, registers, effects)),
        ActionKind::BecomeMonarch => Some(crate::payloads::evaluate_monarch_action(
            inputs, registers, effects,
        )),
        ActionKind::MakeDayOrNight => Some(set_day_night(inputs, registers, effects)),
        ActionKind::PlanarAction => Some(planar_action(inputs, registers, effects)),
        ActionKind::PlanarDeckCards => Some(planar_deck_cards(inputs, registers, effects)),
        ActionKind::RecordGivenGift => {
            effects.push(ProgramEffect::CoreAction(
                super::CoreActionEffect::RecordGivenGift,
            ));
            Some(Ok(()))
        }
        ActionKind::OpenAttraction => Some(open_attraction(inputs, registers, effects)),
        ActionKind::TakeAbilityAction => Some(take_ability_action(inputs, registers, effects)),
        ActionKind::Ascend => Some(crate::payloads::evaluate_ascend_action(
            inputs, registers, effects,
        )),
        ActionKind::ReduceSpeed => Some(reduce_speed(inputs, registers, effects)),
        ActionKind::IncreaseSpeed => Some(crate::payloads::evaluate_speed_action(
            inputs, registers, effects,
        )),
        ActionKind::DiscardHand | ActionKind::DiscardHands => Some(super::evaluate_discard_hand(
            kind, inputs, registers, effects,
        )),
        _ => None,
    }
}

fn reduce_speed(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, amount, floor] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::ReduceSpeed));
    };
    let amount = super::int_value(registers, amount.index)?;
    let floor = super::int_value(registers, floor.index)?;
    if amount < 0 || floor < 0 {
        return Err(EvaluationError::UnsupportedAction(ActionKind::ReduceSpeed));
    }
    effects.push(ProgramEffect::CoreAction(
        super::CoreActionEffect::ReduceSpeed {
            player: super::player_value(registers, player.index)?,
            amount,
            floor,
        },
    ));
    Ok(())
}

/// Rule 701.51: the number is how many Attractions the player opens.
fn open_attraction(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let refused = EvaluationError::UnsupportedAction(ActionKind::OpenAttraction);
    let [player, count] = inputs else {
        return Err(refused);
    };
    let count = u32::try_from(super::int_value(registers, count.index)?).map_err(|_| refused)?;
    effects.push(ProgramEffect::CoreAction(
        super::CoreActionEffect::OpenAttraction {
            player: super::player_value(registers, player.index)?,
            count,
        },
    ));
    Ok(())
}

/// Rules 311.7, 701.31 and 901.9: the number 1 planeswalks, the number 2
/// makes chaos ensue and the number 3 rolls the planar die. The number 4
/// reveals the top card of the player's planar deck and the number 5 puts
/// that card on the bottom.
fn planar_action(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let refused = EvaluationError::UnsupportedAction(ActionKind::PlanarAction);
    let [player, action] = inputs else {
        return Err(refused);
    };
    let action = super::int_value(registers, action.index)?;
    let player = super::player_value(registers, player.index)?;
    let act = match action {
        1 => PlanarAct::Planeswalk,
        2 => PlanarAct::Chaos,
        3 => {
            effects.push(ProgramEffect::RollPlanarDie { player });
            return Ok(());
        }
        4 => PlanarAct::RevealTop,
        5 => PlanarAct::TopToBottom,
        _ => return Err(refused),
    };
    effects.push(ProgramEffect::CoreAction(super::CoreActionEffect::Planar {
        player,
        act,
    }));
    Ok(())
}

/// Rules 701.31 and 901.3: the number names what the player does with the
/// cards of their planar deck.
fn planar_deck_cards(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let refused = EvaluationError::UnsupportedAction(ActionKind::PlanarDeckCards);
    let [player, cards, act] = inputs else {
        return Err(refused);
    };
    let act = PlanarDeckAct::from_number(super::int_value(registers, act.index)?).ok_or(refused)?;
    effects.push(ProgramEffect::CoreAction(
        super::CoreActionEffect::PlanarDeck {
            player: super::player_value(registers, player.index)?,
            cards: super::object_set_value(registers, cards.index)?.to_vec(),
            act,
        },
    ));
    Ok(())
}

/// Rule 731.1: the instruction names the designation that the game gains.
fn set_day_night(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [night] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::MakeDayOrNight,
        ));
    };
    let night = matches!(
        super::require(registers, night.index, vizier_rules::ValueType::Bool)?,
        super::RuntimeValue::Bool(true)
    );
    effects.push(ProgramEffect::CoreAction(
        super::CoreActionEffect::MakeDayOrNight { night },
    ));
    Ok(())
}

fn take_ability_action(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [ability] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::TakeAbilityAction,
        ));
    };
    let ability = super::ability_value(registers, ability.index)?;
    effects.push(ProgramEffect::CoreAction(
        super::CoreActionEffect::TakeAbilityAction { ability },
    ));
    Ok(())
}
