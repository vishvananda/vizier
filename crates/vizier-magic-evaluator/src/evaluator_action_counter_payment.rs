//! Counter-unless-paid action evaluation.

use super::{
    ActionKind, EvaluationError, ProgramEffect, Register, RegisterFile, bool_value, int_value,
    target_value,
};
use vizier_content_magic::CounterPaymentSpec;

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [
        target,
        amount,
        tap_mana_lands_if_unpaid,
        empty_mana_pool_if_unpaid,
    ] = inputs
    else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::CounterTargetUnlessControllerPays,
        ));
    };
    let amount = int_value(registers, amount.index)?;
    if let Some((colored, generic_amount)) = CounterPaymentSpec::decode_mana_alternatives(amount) {
        let colored = match colored {
            vizier_content_magic::ManaColor::White => crate::state::Color::White,
            vizier_content_magic::ManaColor::Blue => crate::state::Color::Blue,
            vizier_content_magic::ManaColor::Black => crate::state::Color::Black,
            vizier_content_magic::ManaColor::Red => crate::state::Color::Red,
            vizier_content_magic::ManaColor::Green => crate::state::Color::Green,
            vizier_content_magic::ManaColor::Colorless => {
                return Err(EvaluationError::InvalidManaKind(0));
            }
        };
        effects.push(
            ProgramEffect::CounterTargetUnlessControllerPaysAlternatives {
                target: target_value(registers, target.index)?.clone(),
                colored,
                generic_amount,
                tap_mana_lands_if_unpaid: bool_value(registers, tap_mana_lands_if_unpaid.index)?,
                empty_mana_pool_if_unpaid: bool_value(registers, empty_mana_pool_if_unpaid.index)?,
            },
        );
        return Ok(());
    }
    if amount < 0 && amount != CounterPaymentSpec::TARGET_TOUGHNESS_SENTINEL {
        return Err(EvaluationError::InvalidManaAmount(amount));
    }
    effects.push(ProgramEffect::CounterTargetUnlessControllerPays {
        target: target_value(registers, target.index)?.clone(),
        amount,
        tap_mana_lands_if_unpaid: bool_value(registers, tap_mana_lands_if_unpaid.index)?,
        empty_mana_pool_if_unpaid: bool_value(registers, empty_mana_pool_if_unpaid.index)?,
    });
    Ok(())
}
