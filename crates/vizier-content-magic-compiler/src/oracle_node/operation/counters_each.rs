//! "Put a number of counters on each of them equal to" a value of that
//! object: each recipient gets its own number, and all the counters are put
//! at once (rules 107.1b and 122.6).
//!
//! Work: one pass over the recipients, each with a constant number of reads.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, ValueType,
};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{objects, values, vocabulary};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::PutCountersEach {
        objects,
        kind,
        amount,
        up_to: false,
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("choosing how many counters each object gets"),
        ));
    };
    if scope.affected_item.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("value of each affected object"),
        ));
    }
    let counter = lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
    let (set, maximum) = lowering
        .field("objects", |lowering| {
            objects::lower_objects(lowering, scope, objects)
        })?
        .into_set(scope);
    scope.emitter.require(Capability::CounterChangeProposal);
    scope.emitter.open_block();
    let tag = scope.emitter.constant(counter.runtime_tag());
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    scope.affected_item = Some(item);
    let number = lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, amount)
    });
    scope.affected_item = None;
    let number = number.inspect(|&number| {
        let target = objects::as_target(scope, item);
        scope.emitter.push(Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: vec![target, tag, number],
        });
    });
    let each = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: set,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations: each,
    });
    let batch = scope.emitter.close_block();
    number?;
    scope.emitter.push(Operation::Simultaneous {
        maximum: MAXIMUM_BOUNDED_ITEMS,
        operations: batch,
    });
    Ok(())
}
