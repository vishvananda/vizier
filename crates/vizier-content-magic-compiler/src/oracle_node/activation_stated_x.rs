//! "X is the number of cards in your hand.": the text states the X of an
//! activation cost, so its player announces that number and no other
//! (rules 107.3c and 601.2b). The number is read as the ability is announced.
//!
//! Work: one lowering of the expression, linear in its nodes.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_content_magic::StatedX;
use vizier_rules::Program;

use super::activation::NodeActivation;
use super::context::{Lowered, Lowering, NodeCapability};
use crate::{ActivationAuthority, ManaSymbol};

/// The program of the stated number, when the limits are one "X is V" that a
/// read of the source and its controller gives.
pub(super) fn lower(
    lowering: &mut Lowering,
    limits: &ir::ActivationLimits,
) -> Option<StatedX<Program>> {
    let [
        ir::Change::ActivationRule(ir::ActivationRule::XIs(ir::NumberTest::Compare {
            comparison: ir::Comparison::Equal,
            value,
        })),
    ] = limits.modifiers.as_slice()
    else {
        return None;
    };
    let mut reads = ExiledCard(false);
    value.walk(&mut reads);
    let value = lowering.trial(|lowering| super::target_bound::stated(lowering, value))?;
    Some(StatedX {
        value,
        of_exiled_card: reads.0,
    })
}

/// Whether the number reads "the exiled card" (rule 607.2). A count of the
/// cards exiled with the source names no card by this word.
struct ExiledCard(bool);

impl Visitor for ExiledCard {
    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        self.0 |= matches!(
            object,
            ir::ObjectRef::Query { objects, index: 0 }
                if super::exile_record::names(objects)
        );
        true
    }
}

/// Put the number on a cost whose mana has an X.
pub(super) fn attach(
    lowering: &mut Lowering,
    limits: &ir::ActivationLimits,
    cost: &mut NodeActivation,
    value: StatedX<Program>,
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
