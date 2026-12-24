//! "Distribute N counters among targets": each target gets the share that
//! the announcement gave it (rules 601.2d and 608.2b).

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability};

use super::apply;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::vocabulary;

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    placement: &ir::CounterPlacement,
) -> Lowered<()> {
    let kind = lowering.field("kind", |lowering| {
        vocabulary::counter_kind(lowering, &placement.kind)
    })?;
    let named = matches!(
        placement.recipients,
        ir::Recipients::Objects(ir::ObjectSet::Targets(ir::TargetSlot(0)))
    );
    let Some(division) = scope
        .bindings
        .division
        .as_mut()
        .filter(|d| named && placement.selection.is_none() && d.objects && !d.consumed)
    else {
        return Err(lowering.refuse(
            "Expr",
            &placement.amount,
            NodeCapability::Binding("counter division"),
        ));
    };
    division.consumed = true;
    let (targets, total, group) = (division.targets, division.total, division.group);
    scope
        .keywords
        .extend(crate::GrantedKeyword::from_counter(kind));
    let counter = scope.emitter.constant(kind.runtime_tag());
    scope.emitter.require(Capability::CounterChangeProposal);
    apply(
        scope,
        ActionKind::DistributeCounters,
        vec![targets, counter, total, group],
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}
