//! The cost change that a granted permission gives to a spell cast by it:
//! "that spell costs {2} less to cast", "a spell cast by an opponent this way
//! costs {2} more", "that spell has undaunted" (rules 601.2f and 702.125).

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{GrantCost, GrantCostChange};

/// The one effect of the permission that changes a cost. `None` is another
/// effect.
pub(super) fn read(effects: &[ir::Operand]) -> Option<GrantCost> {
    let [effect] = effects else {
        return None;
    };
    let (form, operands) = spell_effect(effect)?;
    if form == "If" {
        let [ir::Operand::Condition(condition), then] = operands else {
            return None;
        };
        if !cast_by_an_opponent(condition) {
            return None;
        }
        let (form, operands) = spell_effect(then)?;
        return Some(GrantCost {
            change: change(form, operands)?,
            opponents_only: true,
        });
    }
    Some(GrantCost {
        change: change(form, operands)?,
        opponents_only: false,
    })
}

fn spell_effect(effect: &ir::Operand) -> Option<(&str, &[ir::Operand])> {
    let effect = if let ir::Operand::List(members) = effect {
        let [member] = members.as_slice() else {
            return None;
        };
        member
    } else {
        effect
    };
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = effect
    else {
        return None;
    };
    (family == "SpellEffect").then_some((form.as_str(), operands.as_slice()))
}

fn change(form: &str, operands: &[ir::Operand]) -> Option<GrantCostChange> {
    if form == "Undaunted" && operands.is_empty() {
        return Some(GrantCostChange::Undaunted);
    }
    let [
        ir::Operand::Term {
            family,
            form: symbol,
            operands: amount,
        },
    ] = operands
    else {
        return None;
    };
    let [ir::Operand::Integer(amount)] = amount.as_slice() else {
        return None;
    };
    let amount = u16::try_from(*amount).ok().filter(|amount| *amount > 0)?;
    match (form, family.as_str(), symbol.as_str()) {
        ("IncreaseManaCost", "ManaSymbol", "ManaCostGeneric") => {
            Some(GrantCostChange::Increase(amount))
        }
        ("DecreaseManaCost", "CostReductionSymbol", "CostReduceGeneric") => {
            Some(GrantCostChange::Reduce(amount))
        }
        (_, _, _) => None,
    }
}

/// "A spell cast by an opponent this way".
fn cast_by_an_opponent(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Scoped,
            filter: ir::ObjectFilter::Cast {
                by: Some(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)),
                from: None,
            },
        }
    )
}
