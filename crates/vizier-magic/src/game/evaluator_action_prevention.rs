//! Finite and source-combat shields with optional repeatable payments.

use vizier_rules::{ActionKind, Register};

use super::{
    EvaluationError, ProgramEffect, RegisterFile, int_value, mana_kind, positive_mana_amount,
    target_value,
};

pub(super) fn evaluate_shield(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let kind = ActionKind::CreatePreventionShield;
    let [target, shield, payment @ ..] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    let target = target_value(registers, target.index)?.clone();
    let amount = int_value(registers, shield.index)?;
    let permission = match payment {
        [] => None,
        [cost, per_payment] => Some(ProgramEffect::CreatePreventionPaymentPermission {
            target: target.clone(),
            cost: positive_mana_amount(int_value(registers, cost.index)?)?,
            color: None,
            colored_cost: 0,
            source_only: false,
            amount: prevention_per_payment(registers, *per_payment)?,
        }),
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    };
    effects.push(ProgramEffect::CreatePreventionShield { target, amount });
    effects.extend(permission);
    Ok(())
}

pub(super) fn evaluate_source_combat_payment(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [source, cost, color, colored_cost, per_payment] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::CreateObjectCombatDamagePrevention,
        ));
    };
    effects.push(ProgramEffect::CreatePreventionPaymentPermission {
        target: target_value(registers, source.index)?.clone(),
        cost: positive_mana_amount(int_value(registers, cost.index)?)?,
        color: Some(mana_kind(int_value(registers, color.index)?)?),
        colored_cost: positive_mana_amount(int_value(registers, colored_cost.index)?)?,
        source_only: true,
        amount: prevention_per_payment(registers, *per_payment)?,
    });
    Ok(())
}

fn prevention_per_payment(
    registers: &RegisterFile,
    amount: Register,
) -> Result<i64, EvaluationError> {
    let amount = int_value(registers, amount.index)?;
    if amount <= 0 {
        return Err(EvaluationError::InvalidManaAmount(amount));
    }
    Ok(amount)
}
