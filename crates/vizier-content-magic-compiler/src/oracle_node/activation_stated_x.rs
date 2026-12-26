//! "X is the number of cards in your hand.": the text states the X of an
//! activation cost, so its player announces that number and no other
//! (rules 107.3c and 601.2b). The number is read as the ability is announced.
//!
//! Work: one lowering of the expression, linear in its nodes.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::StaticContributionValue;
use vizier_rules::Program;

use super::activation::NodeActivation;
use super::context::{Lowered, Lowering, NodeCapability};
use crate::{ActivationAuthority, ManaSymbol};

/// The program of the stated number, when the limits are one "X is V" that a
/// read of the source and its controller gives.
pub(super) fn lower(
    lowering: &mut Lowering,
    limits: &ir::ActivationLimits,
) -> Option<StaticContributionValue<Program>> {
    let [
        ir::Change::ActivationRule(ir::ActivationRule::XIs(ir::NumberTest::Compare {
            comparison: ir::Comparison::Equal,
            value,
        })),
    ] = limits.modifiers.as_slice()
    else {
        return None;
    };
    lowering.trial(|lowering| super::target_bound::counted(lowering, value))
}

/// Put the number on a cost whose mana has an X.
pub(super) fn attach(
    lowering: &mut Lowering,
    limits: &ir::ActivationLimits,
    cost: &mut NodeActivation,
    value: StaticContributionValue<Program>,
    ordinary: bool,
) -> Lowered<()> {
    let printed_x = cost
        .mana_cost
        .as_ref()
        .is_some_and(|mana| mana.symbols.contains(&ManaSymbol::Variable));
    if !ordinary
        || !printed_x
        || cost.authority != ActivationAuthority::Controller
        || cost.variable_mana_cost_counter.is_some()
    {
        return Err(lowering.refuse(
            "ActivationLimits",
            limits,
            NodeCapability::Binding("stated X"),
        ));
    }
    cost.variable_mana_cost_value = Some(value);
    Ok(())
}
