//! Putting on one object the counters that another has or had (rules 121.1
//! and 122.8). A named kind is one count and one change for each recipient.
//! Every kind together is the action that reads the counters of a permanent, or
//! of a departed one, once and places them in one batch.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, QueryKind, ValueType,
};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::super::operation::{apply, choose_kind, propose, smaller_number};
use super::super::{object_refs, objects, vocabulary};

/// How many counters of the named kind each recipient gets.
#[derive(Clone, Copy)]
enum Copies {
    All,
    AtMostOne,
}

pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::DuplicateCounters {
        from,
        to,
        copies,
        kind,
    } = operation
    else {
        unreachable!()
    };
    let mode = match (kind, copies) {
        (None, ir::CounterCopies::All) => Ok(None),
        (Some(kind), ir::CounterCopies::All) => Ok(Some((kind, Copies::All))),
        (Some(kind), ir::CounterCopies::One | ir::CounterCopies::OneOfEachKind) => {
            Ok(Some((kind, Copies::AtMostOne)))
        }
        (None, ir::CounterCopies::OneOfEachKind) => {
            return another_of_each(lowering, scope, operation, from, to);
        }
        (None, ir::CounterCopies::One) => {
            return another_of_chosen(lowering, scope, operation, from, to);
        }
        (None, ir::CounterCopies::UpToOne) => Err("choosing which kind of counter to copy"),
        (Some(_), ir::CounterCopies::UpToOne) => Err("an optional copied counter"),
        (_, ir::CounterCopies::OneMissing) => {
            Err("choosing a counter of a kind that the recipient lacks")
        }
        (_, ir::CounterCopies::OneOfEachKindDistributed) => {
            Err("distributing copied counters of each kind")
        }
    };
    let mode = mode.map_err(|missing| gap(lowering, operation, missing))?;
    let donor = match from {
        ir::CounterSource::On(ir::Recipients::Objects(ir::ObjectSet::One(donor))) => donor,
        ir::CounterSource::On(_) => {
            return Err(gap(
                lowering,
                operation,
                "copying the counters of other than one object",
            ));
        }
        ir::CounterSource::EventPut => {
            return Err(gap(
                lowering,
                operation,
                "copying the counters that an event put",
            ));
        }
    };
    match mode {
        Some((kind, copies)) => one_kind(lowering, scope, donor, to, kind, copies),
        None => every_kind(lowering, scope, operation, donor, to),
    }
}

fn gap(lowering: &mut Lowering, operation: &ir::Operation, missing: &'static str) -> Refused {
    lowering.refuse("Operation", operation, NodeCapability::Engine(missing))
}

/// "For each kind of counter on X, give X another counter of that kind": the
/// one permanent or player that the announcement targets (rule 122.1).
fn another_of_each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    from: &ir::CounterSource,
    to: &ir::Recipients,
) -> Lowered<()> {
    let target = same_target(from, to)
        .and_then(|(slot, index)| scope.bindings.target(slot, index))
        .ok_or_else(|| {
            gap(
                lowering,
                operation,
                "giving one more counter of each kind that a recipient has",
            )
        })?;
    // The action reads the recipient as it is when the program runs.
    if scope.emitter.changes_counters() {
        scope.counts_after_change = true;
    }
    let recipient = objects::as_target(scope, target.register);
    apply(
        scope,
        ActionKind::GiveAnotherOfEachCounter,
        vec![recipient],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// "Choose a counter on target permanent or player. Give that permanent or
/// player another counter of that kind": the controller chooses the kind as
/// the instruction resolves (rules 608.2d and 122.1). Without a counter
/// nothing is asked (rule 609.3).
fn another_of_chosen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    from: &ir::CounterSource,
    to: &ir::Recipients,
) -> Lowered<()> {
    let missing = "choosing which kind of counter to copy";
    let target = same_target(from, to)
        .and_then(|(slot, index)| scope.bindings.target(slot, index))
        .filter(|_| scope.loop_player.is_none())
        .ok_or_else(|| gap(lowering, operation, missing))?;
    let recipient = objects::as_target(scope, target.register);
    let one = scope.emitter.constant(1);
    let place = scope.emitter.constant(0);
    let tag = choose_kind(scope, recipient, one, place);
    let delta = scope.emitter.constant(1);
    propose(
        scope,
        ProposalKind::CounterChange,
        Capability::CounterChangeProposal,
        &[recipient, tag, delta],
    );
    Ok(())
}

/// The one announced target that both gives and receives, when they are the
/// same object or the same player.
fn same_target(from: &ir::CounterSource, to: &ir::Recipients) -> Option<(u16, u16)> {
    let ir::CounterSource::On(from) = from else {
        return None;
    };
    let same_kind = matches!(
        (from, to),
        (ir::Recipients::Objects(_), ir::Recipients::Objects(_))
            | (ir::Recipients::Players(_), ir::Recipients::Players(_))
    );
    named_target(from).filter(|from| same_kind && named_target(to) == Some(*from))
}

/// The kind and place of one announced target that the words name alone.
fn named_target(recipients: &ir::Recipients) -> Option<(u16, u16)> {
    if let ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index })) =
        recipients
    {
        Some((slot.0, *index))
    } else if let ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::Target {
        slot,
        index,
    })) = recipients
    {
        Some((slot.0, *index))
    } else {
        None
    }
}

/// The donor's count, read once, on each recipient.
fn one_kind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    donor: &ir::ObjectRef,
    recipients: &ir::Recipients,
    kind: &oracle_ir::counter::CounterKind,
    copies: Copies,
) -> Lowered<()> {
    let counter = lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
    scope
        .keywords
        .extend(crate::GrantedKeyword::from_counter(counter));
    objects::each_recipient(
        lowering,
        scope,
        recipients,
        |lowering, scope| {
            let donor = lowering.field("from", |lowering| {
                object_refs::known(lowering, scope, donor)
            })?;
            // The resolution cursor commits an earlier change first.
            if scope.emitter.changes_counters() {
                scope.counts_after_change = true;
            }
            let tag = scope.emitter.constant(counter.runtime_tag());
            let count = scope.emitter.register(ValueType::Int);
            scope.emitter.require(Capability::StateQuery);
            scope.emitter.push(Operation::Query {
                out: count,
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs: vec![donor, tag],
            });
            let count = match copies {
                Copies::All => count,
                Copies::AtMostOne => {
                    let one = scope.emitter.constant(1);
                    smaller_number(scope, one, count)
                }
            };
            Ok((tag, count))
        },
        |scope, recipient, (tag, count)| {
            propose(
                scope,
                ProposalKind::CounterChange,
                Capability::CounterChangeProposal,
                &[recipient, tag, count],
            );
        },
    )
}

/// Rules 122.8 and 608.2h: every kind that the donor has, or had when it left
/// the battlefield, on each recipient.
fn every_kind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    donor: &ir::ObjectRef,
    recipients: &ir::Recipients,
) -> Lowered<()> {
    // The action reads the donor as it is when the program runs.
    if scope.emitter.changes_counters() {
        scope.counts_after_change = true;
    }
    let single = |lowering: &mut Lowering, scope: &mut Scope, recipient| {
        let recipient = objects::as_target(scope, recipient);
        let donor = lowering.field("from", |lowering| {
            object_refs::known(lowering, scope, donor)
        })?;
        put_retained(scope, donor, recipient);
        Ok(())
    };
    let other = "copying every kind of counter onto a recipient that is not a permanent";
    match recipients {
        ir::Recipients::Objects(ir::ObjectSet::Targets(slot)) | ir::Recipients::Targets(slot) => {
            let Some(group) = scope.bindings.group(slot.0).filter(|group| group.permanent) else {
                return Err(gap(lowering, operation, other));
            };
            // The deployed program of an observed departure binds its own
            // inputs.
            if group.maximum == 1
                && slot.0 == 0
                && scope
                    .emitter
                    .duplicate_to_group(group.targets, group.objects)
            {
                return Ok(());
            }
            objects::for_each_selected(lowering, scope, group.objects, group.maximum, single)
        }
        ir::Recipients::Objects(ir::ObjectSet::One(object)) => {
            if let ir::ObjectRef::Target { slot, index } = object
                && !scope
                    .bindings
                    .target(slot.0, *index)
                    .is_some_and(|target| target.permanent)
            {
                return Err(gap(lowering, operation, other));
            }
            let recipient = lowering.field("to", |lowering| {
                objects::lower_object(lowering, scope, object)
            })?;
            single(lowering, scope, recipient)
        }
        ir::Recipients::Objects(set) => {
            let recipients = lowering.field("to", |lowering| {
                objects::lower_objects(lowering, scope, set)
            })?;
            match recipients {
                objects::Objects::One(recipient) => single(lowering, scope, recipient),
                objects::Objects::Set(set, maximum) => {
                    objects::for_each_selected(lowering, scope, set, maximum, single)
                }
            }
        }
        ir::Recipients::Players(_)
        | ir::Recipients::Union(_)
        | ir::Recipients::AttackedBy(_)
        | ir::Recipients::Target { .. }
        | ir::Recipients::Chosen
        | ir::Recipients::DamagedByEvent => Err(gap(lowering, operation, other)),
    }
}

/// Every kind of one object's counters on one recipient, as one action.
pub(in crate::oracle_node) fn put_retained(
    scope: &mut Scope,
    donor: vizier_rules::Register,
    recipient: vizier_rules::Register,
) {
    apply(
        scope,
        ActionKind::DuplicateDepartedCounters,
        vec![donor, recipient],
        MAXIMUM_BOUNDED_ITEMS,
    );
}
