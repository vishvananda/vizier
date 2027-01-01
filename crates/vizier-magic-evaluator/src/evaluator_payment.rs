//! A payment instruction locks its mana cost and asks the payer (rule 118).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{ManaCostColor, ManaCostOperand, ManaCostSymbol, Register, ScalarChoiceKind};

use super::{
    EvaluationError, EvaluationState, ProgramEffect, RegisterFile, RuntimeQueries, RuntimeValue,
    int_value, object_value, player_value,
};
use crate::state::{Color, ManaPaymentInstruction, ManaPaymentSettlement, ManaRequirement};

/// Emit the request for one payment. The answer arrives in `out` when the
/// resolution continues.
pub(super) fn evaluate(
    queries: &dyn RuntimeQueries,
    out: Register,
    cost: &ManaCostOperand,
    payer: Register,
    registers: &mut RegisterFile,
    state: &mut EvaluationState,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let invalid = |register: Register| state.invalid_registers.contains(&register.index);
    if invalid(payer) || cost.generic.is_some_and(invalid) || cost.of.is_some_and(invalid) {
        state.invalid_registers.insert(out.index);
        return Ok(());
    }
    let generic = cost
        .generic
        .map(|register| int_value(registers, register.index))
        .transpose()?;
    let paying = player_value(registers, payer.index)?;
    // Repeated payments offer the cost of one unit. Their upper bound
    // stays in the frozen registers until the payment is settled.
    if cost.repeated && generic.is_some_and(|maximum| maximum <= 0) {
        registers.insert(out.index, RuntimeValue::Bool(false));
        return Ok(());
    }
    let mut required = requirements(&cost.symbols, generic.filter(|_| !cost.repeated));
    if cost.any && cost.symbols.is_empty() {
        // The request of a payment of any amount names only its greatest
        // amount, also when that amount is zero.
        required = generic
            .map(|maximum| ManaRequirement::Generic(maximum.max(0).into()))
            .into_iter()
            .collect();
    }
    if let Some(of) = cost.of {
        let object = object_value(registers, of.index)?;
        // An object with no mana cost cannot be paid for (rule 118.6).
        let Some(printed) = queries.object_payable_mana_cost(object) else {
            registers.insert(out.index, RuntimeValue::Bool(false));
            return Ok(());
        };
        required.extend(reduced(printed, cost.less));
    }
    registers.insert(
        out.index,
        RuntimeValue::PendingChoice(ScalarChoiceKind::Boolean),
    );
    effects.push(ProgramEffect::ManaPayment(ManaPaymentInstruction {
        player: paying,
        cost: required,
        settlement: ManaPaymentSettlement::Answer(out.index),
    }));
    Ok(())
}

/// The requirements of a printed cost and a computed generic amount. An
/// amount below zero is zero (rule 107.1b).
fn requirements(symbols: &[ManaCostSymbol], generic: Option<i64>) -> Vec<ManaRequirement> {
    symbols
        .iter()
        .map(|symbol| match *symbol {
            ManaCostSymbol::Generic(amount) => ManaRequirement::Generic(i64::from(amount).into()),
            ManaCostSymbol::Colored(color) => ManaRequirement::Colored(color_of(color), 1.into()),
            ManaCostSymbol::Hybrid(first, second) => {
                ManaRequirement::Hybrid(color_of(first), color_of(second), 1.into())
            }
            ManaCostSymbol::Colorless => ManaRequirement::Colorless(1.into()),
            ManaCostSymbol::Snow => ManaRequirement::Snow(1.into()),
        })
        .chain(
            generic
                .filter(|amount| *amount > 0)
                .map(|amount| ManaRequirement::Generic(amount.into())),
        )
        .collect()
}

/// Take `less` off the generic mana (rule 601.2f).
fn reduced(mut cost: Vec<ManaRequirement>, less: u32) -> Vec<ManaRequirement> {
    let mut less = i64::from(less);
    for requirement in &mut cost {
        if let ManaRequirement::Generic(amount) = requirement {
            let taken = amount.get().min(less);
            less -= taken;
            *amount = (amount.get() - taken).into();
        }
    }
    cost
}

const fn color_of(color: ManaCostColor) -> Color {
    match color {
        ManaCostColor::White => Color::White,
        ManaCostColor::Blue => Color::Blue,
        ManaCostColor::Black => Color::Black,
        ManaCostColor::Red => Color::Red,
        ManaCostColor::Green => Color::Green,
    }
}
