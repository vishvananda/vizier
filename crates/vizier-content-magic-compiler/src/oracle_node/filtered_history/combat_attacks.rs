//! "If a Pirate attacked this combat": the creatures declared as attackers
//! in the present combat, each as it was then, also one that left since.
//!
//! Work: constant.

use oracle_ir_grammar::model::ir;
use vizier_rules::{HistoryEvent, HistoryReduction, Register};

use super::{Counted, emit};
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};

pub(in crate::oracle_node) fn takes(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            ..
        }
    )
}

pub(in crate::oracle_node) fn count(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    event: &ir::EventSpec,
) -> Lowered<Register> {
    let ir::EventSpec::Object {
        event: ir::ObjectEvent::Attacks,
        objects,
    } = event
    else {
        let gap = NodeCapability::Engine("history of a window other than this turn");
        return Err(lowering.refuse("Expr", expr, gap));
    };
    let counted = Counted {
        event: HistoryEvent::CombatAttack,
        objects,
        actor: None,
    };
    let refused = |lowering: &mut Lowering, gap: &'static str| {
        lowering.refuse("Expr", expr, NodeCapability::Engine(gap))
    };
    let reduction = HistoryReduction::Count;
    emit(lowering, scope, &refused, counted, reduction, None)
}
