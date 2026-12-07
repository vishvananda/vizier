//! Typed damage actions whose recipients bypass or negotiate the ordinary
//! damage pipeline.

use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Register};

use super::{
    EvaluationError, ProgramEffect, RegisterFile, int_value, mana_kind, player_set_value,
    target_value,
};

pub(super) fn evaluate_unpreventable_creature_damage(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let kind = ActionKind::DealTargetDamageUnpreventableIfCreature;
    let [target, amount] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    let amount = int_value(registers, amount.index)?;
    if amount < 0 {
        return Err(EvaluationError::InvalidActionCount(amount));
    }
    effects.push(
        ProgramEffect::DamageCannotBePreventedOrRedirectedIfCreature {
            target: target_value(registers, target.index)?.clone(),
            amount,
        },
    );
    Ok(())
}

pub(super) fn evaluate_each_player_damage_payment(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let kind = ActionKind::DamageEachPlayerUnlessPlayerPays;
    let [players, amount, colored_kind, generic_amount] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    let players = player_set_value(registers, players.index)?.to_vec();
    if players.is_empty() || players.len() > usize::from(MAXIMUM_BOUNDED_ITEMS) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: players.len(),
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
    }
    let amount = int_value(registers, amount.index)?;
    let generic_amount = int_value(registers, generic_amount.index)?;
    if amount <= 0 {
        return Err(EvaluationError::InvalidActionCount(amount));
    }
    if generic_amount <= 0 {
        return Err(EvaluationError::InvalidManaAmount(generic_amount));
    }
    effects.push(ProgramEffect::DamageEachPlayerUnlessPays {
        players,
        amount,
        colored_kind: mana_kind(int_value(registers, colored_kind.index)?)?,
        generic_amount,
    });
    Ok(())
}
