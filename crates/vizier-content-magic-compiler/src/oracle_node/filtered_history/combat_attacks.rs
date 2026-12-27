//! "If a Pirate attacked this combat": the creatures declared as attackers
//! in the present combat, each as it was then, also one that left since.
//!
//! Also "if they were attacked this turn by ..." (rule 508.3e).
//!
//! Work: constant.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    HistoryEvent, HistoryReduction, IntegerComparison, Operation, Register, ValueType,
};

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

/// "If they were attacked this turn by an Assassin you controlled": whether
/// a permanent that the filter accepts was declared to attack `player`.
pub(in crate::oracle_node) fn attacked_by(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectFilter,
    player: Register,
) -> Lowered<Register> {
    let counted = Counted {
        event: HistoryEvent::AttackOnPlayer,
        objects,
        actor: None,
    };
    let refused = |lowering: &mut Lowering, gap: &'static str| {
        lowering.refuse("ObjectFilter", objects, NodeCapability::Engine(gap))
    };
    let reduction = HistoryReduction::Count;
    let count = emit(lowering, scope, &refused, counted, reduction, Some(player))?;
    let one = scope.emitter.constant(1);
    let holds = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: holds,
        left: count,
        right: one,
        comparison: IntegerComparison::GreaterThanOrEqual,
    });
    Ok(holds)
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
