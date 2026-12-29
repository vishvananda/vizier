//! Doubling the counters of one kind (rule 701.10e): each recipient gets as
//! many of those counters as it has. The count is read at the instruction and
//! the result is an ordinary counter change, so replacement effects apply.
//! A group is one batch: every count is read before any counter is put. The
//! work is one read and one proposal for each recipient.

use vizier_rules::QueryKind;

use super::super::{keyword_action, object_refs};
use super::{
    Capability, Lowered, Lowering, Operation, ProposalKind, Scope, ValueType, ir, objects, propose,
    vocabulary,
};

pub(super) fn double_counters(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::DoubleCounters {
        objects: recipients,
        kind,
    } = operation
    else {
        unreachable!()
    };
    let Some(kind) = kind else {
        return double_every_kind(lowering, scope, recipients);
    };
    let counter = lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
    let recipients = lowering.field("objects", |lowering| {
        objects::lower_objects(lowering, scope, recipients)
    })?;
    if scope.emitter.changes_counters() {
        scope.counts_after_change = true;
    }
    scope.keyword_actions.insert("Double");
    scope
        .keywords
        .extend(crate::GrantedKeyword::from_counter(counter));
    recipients.each(lowering, scope, |_, scope, recipient| {
        let recipient = objects::as_target(scope, recipient);
        let tag = scope.emitter.constant(counter.runtime_tag());
        let amount = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: amount,
            kind: QueryKind::ObjectCounterCount,
            inputs: vec![recipient, tag],
        });
        propose(
            scope,
            ProposalKind::CounterChange,
            Capability::CounterChangeProposal,
            &[recipient, tag, amount],
        );
        Ok(())
    })
}

/// Rule 701.10e for every kind: each permanent is the donor and the recipient
/// of its own counters. One action for each permanent reads its whole
/// inventory, and the changes of all of them are one batch.
fn double_every_kind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipients: &ir::ObjectSet,
) -> Lowered<()> {
    let recipients = lowering.field("objects", |lowering| {
        objects::lower_objects(lowering, scope, recipients)
    })?;
    if scope.emitter.changes_counters() {
        scope.counts_after_change = true;
    }
    scope.keyword_actions.insert("Double");
    let double = |_: &mut Lowering, scope: &mut Scope, recipient| {
        let donor = object_refs::object_of(scope, recipient);
        let recipient = objects::as_target(scope, recipient);
        keyword_action::put_retained(scope, donor, recipient);
        Ok(())
    };
    match recipients {
        objects::Objects::One(recipient) => double(lowering, scope, recipient),
        objects::Objects::Set(set, maximum) => {
            objects::for_each_selected(lowering, scope, set, maximum, double)
        }
    }
}
