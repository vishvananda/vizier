//! Validate announced variables against the elected alternative mana cost.
use super::MagicEngine;
use crate::state::{StackChoices, VariableId};
use vizier_content_magic::{CostExprId, ManaSymbol};
use vizier_core::CheckedI64;

pub(super) fn valid(engine: &MagicEngine, cost: CostExprId, choices: &StackChoices) -> bool {
    let Some(expression) = engine.pack.catalog().cost(cost) else {
        return false;
    };
    holds(
        engine,
        cost,
        choices,
        expression.symbols.contains(&ManaSymbol::Variable),
    )
}

/// The variables of a cost that states X, or of one that does not.
fn holds(engine: &MagicEngine, cost: CostExprId, choices: &StackChoices, states_x: bool) -> bool {
    let shape = if states_x {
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
    caster: vizier_core::PlayerId,
    choices: &StackChoices,
) -> bool {
    let cost = if choices.prowl == crate::state::ProwlCost::Paid {
        super::prowl::cost(engine, object)
    } else if choices.surged.is_paid() {
        super::surge::cost(engine, object)
    } else {
        if !super::freerunning::can_elect(engine, object, caster) {
            return false;
        }
        super::freerunning::cost(engine, object)
    };
    // A hand card can state the X of an alternative whose mana has none
    // (rules 107.3a and 601.2b).
    if choices.prowl != crate::state::ProwlCost::Paid
        && choices.surged.is_paid()
        && super::surge::variable_cost(engine, object)
    {
        return cost.is_some_and(|cost| holds(engine, cost, choices, true));
    }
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
