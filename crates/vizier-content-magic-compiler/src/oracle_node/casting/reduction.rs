//! Spell-owned generic reductions, evaluated as part of the total cost.
//!
//! "This spell costs {N} less to cast for each ..." and "where X is ..." are
//! one form: the printed generic amount, multiplied by the value of a
//! read-only program of the spell and its caster. The engine runs the program
//! as it determines the total cost (rule 601.2f).

use oracle_ir_grammar::model::ir;
use vizier_rules::RestrictionKind;

use super::{Lowered, Lowering, NodeAbility, NodeCapability, NodeStatic, TYPE, rule};
use crate::oracle_node::activation_cost;

/// The printed generic amount and the number that it multiplies.
pub(in crate::oracle_node) fn scaled(amount: &ir::Expr) -> Option<(u32, &ir::Expr)> {
    if let ir::Expr::Multiply(left, right) = amount {
        if let ir::Expr::Constant(per) = left.as_ref() {
            return positive(*per).map(|per| (per, right.as_ref()));
        }
        if let ir::Expr::Constant(per) = right.as_ref() {
            return positive(*per).map(|per| (per, left.as_ref()));
        }
    }
    Some((1, amount))
}

fn positive(value: i64) -> Option<u32> {
    u32::try_from(value).ok().filter(|value| *value > 0)
}

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    reductions: &[ir::ManaReduction],
) -> Lowered<NodeAbility> {
    // One entry, which removes its printed units once for each one counted.
    let refuse = |lowering: &mut Lowering| {
        Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("cost reduction of several counted amounts or this color"),
        ))
    };
    let [reduction] = reductions else {
        return refuse(lowering);
    };
    let Some((per, value)) = scaled(&reduction.amount) else {
        return Err(lowering.refuse(
            "Expr",
            &reduction.amount,
            NodeCapability::Slot("positive cost reduction scale"),
        ));
    };
    let printed = ir::ManaReduction {
        color: reduction.color.clone(),
        amount: ir::Expr::Constant(i64::from(per)),
    };
    let Some(super::super::rule_change::Units {
        generic, colored, ..
    }) =
        super::super::rule_change::reduction_units(lowering, std::slice::from_ref(&printed), true)?
    else {
        return refuse(lowering);
    };
    let (program, register) = lowering.field("amount", |lowering| {
        activation_cost::counted(lowering, value, "cost reduction basis")
    })?;
    let mut lowered = rule(
        "static.counted_cost",
        "cost.reduction.self_per_count",
        by_count(
            RestrictionKind::SelfSpellCostReductionByCount,
            [i64::from(generic), i64::from(register)],
            colored,
        ),
    );
    if let NodeAbility::Group(group) = &mut lowered {
        for part in &mut group.parts {
            part.condition = Some(program.clone());
        }
    }
    Ok(lowered)
}

/// The static ability that carries a counted reduction. Its condition program
/// is the count.
pub(super) fn by_count(
    kind: RestrictionKind,
    values: [i64; 2],
    colored: Option<vizier_content_magic::ColoredCostReduction>,
) -> NodeAbility {
    NodeAbility::Static(NodeStatic {
        contribution: None,
        grant: None,
        effects: Vec::new(),
        program: super::self_reduction(kind, &values, colored),
        zones: None,
        additional_costs: Vec::new(),
        event_body: None,
    })
}

#[cfg(test)]
#[path = "reduction_tests.rs"]
mod tests;
