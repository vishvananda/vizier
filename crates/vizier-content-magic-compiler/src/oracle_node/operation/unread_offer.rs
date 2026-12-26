//! An offered action that nothing tests afterwards.
//!
//! The grammar states some "you may" sentences as an optional payment of the
//! controller's own action. Without a test of that payment the offer is a
//! "may" (rule 608.2d). A payment that a test reads has its own owner.
use oracle_ir_grammar::model::ir;

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::flow;

/// A payment that no payment stage takes.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if let Some(offered) = as_may(operation) {
        return flow::lower_instruction(lowering, scope, &offered, false);
    }
    let gap = NodeCapability::Engine("a payment in a position that no payment stage takes");
    Err(lowering.refuse("Operation", operation, gap))
}

/// The "may" that such an offer is.
fn as_may(operation: &ir::Operation) -> Option<ir::Instruction> {
    let ir::Operation::PayCost {
        player: ir::PlayerRef::AbilityController,
        cost,
        optional: true,
    } = operation
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    Some(ir::Instruction::Optional {
        decider: ir::PlayerRef::AbilityController,
        body: body.clone(),
    })
}
