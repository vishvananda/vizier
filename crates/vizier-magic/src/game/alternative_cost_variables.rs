//! Validate announced variables against the elected alternative mana cost.
use super::MagicEngine;
use crate::state::{StackChoices, VariableId};
use vizier_content_magic::{CostExprId, ManaSymbol};
use vizier_core::CheckedI64;

pub(super) fn valid(engine: &MagicEngine, cost: CostExprId, choices: &StackChoices) -> bool {
    let Some(expression) = engine.pack.catalog().cost(cost) else {
        return false;
    };
    let shape = if expression.symbols.contains(&ManaSymbol::Variable) {
        choices.variables.len() == 1
            && choices
                .variables
                .get(&VariableId(0))
                .is_some_and(|value| *value >= CheckedI64::ZERO)
    } else {
        choices.variables.is_empty()
    };
    shape
        && engine
            .pack
            .locked_cost_payment_options(cost, &choices.variables)
            .is_some()
}

/// Both conditional casting keywords retain their election separately from spell modes.
pub(super) fn conditional_valid(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    choices: &StackChoices,
) -> bool {
    let cost = if choices.prowl == crate::state::ProwlCost::Paid {
        super::prowl::cost(engine, object)
    } else if choices.surged.is_paid() {
        super::surge::cost(engine, object)
    } else {
        super::freerunning::cost(engine, object)
    };
    cost.is_some_and(|cost| valid(engine, cost, choices))
}

pub(super) fn blitz_valid(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    choices: &StackChoices,
) -> bool {
    super::blitz::ability(engine, object)
        .and_then(|ability| ability.activation.as_ref()?.mana_cost)
        .is_some_and(|cost| valid(engine, cost, choices))
}
