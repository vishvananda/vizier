//! How many counters an object, a set of objects or a player has (rules 122.1
//! and 608.2h).
//!
//! One object is read by its reference, as it last existed if it left. A set
//! of objects is one sum over the set that a count of those objects selects. A
//! player holds counters of one kind. A read after a counter change sees the
//! committed change: the resolution cursor stops before the read (rule 608.2c).
//!
//! Work: one object takes a constant number of operations; a set takes one
//! pass over its members.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, CounterKind, Operation, QueryKind, Register, ValueType};

use super::super::bindings::{EventPlayer, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::event_subject::ObservedPermanent;
use super::super::object_refs;

/// A read of the observed object itself, distinct from its successor.
pub(in crate::oracle_node) fn counts_event_counters(expr: &ir::Expr) -> bool {
    matches!(expr, ir::Expr::CountCounters {
        recipients,
        information: ir::Information::CurrentOrLastKnown,
        ..
    } if matches!(recipients.as_ref(),
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::EventSubject))))
}

/// The number of counters of the kind `counter` that `recipients` have. No
/// kind asks for the counters of every kind together.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    recipients: &ir::Recipients,
    counter: Option<CounterKind>,
) -> Lowered<Register> {
    // A guarded source placement leaves the original object available
    // across the branch. The resolution cursor commits the proposal first.
    if scope.final_step
        && is_the_source(recipients)
        && let Some((placed, object, tag)) = scope.source_counter_placement
        && object.value_type == ValueType::Object
        && Some(placed) == counter
    {
        scope.source_counter_placement = None;
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::ObjectReferenceCounterCount,
            inputs: vec![object, tag],
        });
        return Ok(out);
    }
    if scope.emitter.changes_counters() {
        scope.counts_after_change = true;
    }
    // An observed player already occupies the trigger's payload slot. The
    // resolving-source query reads the same source incarnation, including
    // last-known information, without claiming a second payload slot.
    // A delayed ability created by a source departure likewise has the
    // departed object as its own source. Its captured card is a distinct
    // object, without the counters the permanent had (122.2, 603.7e).
    if matches!(scope.event_player, EventPlayer::Read(_)) && is_the_source(recipients)
        || scope.scheduled_departure && counts_event_counters(expr)
    {
        scope.emitter.require(Capability::StateQuery);
        let tag = scope.emitter.constant(runtime_tag(counter));
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::ResolvingSourceCounterCount,
            inputs: vec![tag],
        });
        return Ok(out);
    }
    match recipients {
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }))
        | ir::Recipients::Target { slot, index } => {
            let target = scope
                .bindings
                .target(slot.0, *index)
                .filter(|target| target.permanent)
                .ok_or_else(|| {
                    lowering.refuse(
                        "Expr",
                        expr,
                        NodeCapability::Engine("counters of a target that is no permanent"),
                    )
                })?
                .register;
            Ok(if counter.is_some() {
                query(scope, target, QueryKind::ObjectCounterCount, counter)
            } else {
                // The target query reads one kind, so read the object.
                of_one(scope, target, counter)
            })
        }
        ir::Recipients::Objects(ir::ObjectSet::One(object)) => {
            let object = bind(lowering, scope, expr, object)?;
            Ok(of_one(scope, object, counter))
        }
        // A player holds counters too (rule 122.1).
        ir::Recipients::Players(
            players @ (ir::PlayerSet::One(..) | ir::PlayerSet::Targets(..)),
        ) => {
            if counter.is_none() {
                return Err(lowering.refuse(
                    "Expr",
                    expr,
                    NodeCapability::Engine("player counters of every kind"),
                ));
            }
            let player = lowering.field("recipients", |lowering| {
                super::super::players::lower_single_player(lowering, scope, players)
            })?;
            let target = if player.value_type == ValueType::Target {
                player
            } else {
                // A conversion changes nothing, so later reads stay initial.
                let out = scope.emitter.register(ValueType::Target);
                scope
                    .emitter
                    .read_property(player, Operation::AsTarget { out, input: player });
                out
            };
            Ok(query(scope, target, QueryKind::ObjectCounterCount, counter))
        }
        ir::Recipients::Players(players) => {
            if counter.is_none() {
                return Err(lowering.refuse(
                    "Expr",
                    expr,
                    NodeCapability::Engine("player counters of every kind"),
                ));
            }
            super::super::player_extreme::counters(
                lowering,
                scope,
                expr,
                players,
                runtime_tag(counter),
            )
        }
        ir::Recipients::Objects(objects) => {
            super::super::aggregate::counters(lowering, scope, objects, counter)
        }
        ir::Recipients::Union(..) => Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("counter total over several groups of holders"),
        )),
        ir::Recipients::Targets(..)
        | ir::Recipients::AttackedBy(..)
        | ir::Recipients::Chosen
        | ir::Recipients::DamagedByEvent => {
            Err(lowering.refuse("Expr", expr, NodeCapability::Slot("counter recipients")))
        }
    }
}

fn is_the_source(recipients: &ir::Recipients) -> bool {
    matches!(
        recipients,
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    )
}

/// No counter kind has the runtime tag zero: it asks for every kind.
fn runtime_tag(counter: Option<CounterKind>) -> i64 {
    counter.map_or(0, CounterKind::runtime_tag)
}

/// The one object that `object` names: a reference, a target value or the set
/// that a payment recorded.
fn bind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    use ir::ObjectRef as O;
    let missing =
        |lowering: &mut Lowering, name| lowering.refuse("Expr", expr, NodeCapability::Engine(name));
    match object {
        O::GrantingObject => super::super::object_refs::granting_object(scope)
            .ok_or_else(|| missing(lowering, "counters of the object that granted the ability")),
        O::Source => scope
            .bindings
            .source_characteristics(&mut scope.emitter)
            .ok_or_else(|| missing(lowering, "counters of a source that no reference holds")),
        // The permanent of the event, or the one that departed, is read as
        // it last existed (rules 603.10a and 608.2h).
        O::EventSubject
            if scope.observed_permanent.is_some_and(|observed| {
                observed.reads_subject() || observed == ObservedPermanent::DamagedHost
            }) =>
        {
            super::super::event_subject::observed_object(scope)
                .ok_or_else(|| missing(lowering, "counters of the event's object as it was"))
        }
        O::EventSubject if super::super::objects::is_source(scope, object) => scope
            .bindings
            .source_characteristics(&mut scope.emitter)
            .ok_or_else(|| missing(lowering, "counters of a source that no reference holds")),
        O::EventSubject => Err(missing(
            lowering,
            "counters of the event's object as it was",
        )),
        O::Damage(_) if super::super::objects::is_source(scope, object) => scope
            .bindings
            .source_characteristics(&mut scope.emitter)
            .ok_or_else(|| missing(lowering, "counters of a source that no reference holds")),
        O::Damage(_) => object_refs::event_object(scope, object)
            .ok_or_else(|| missing(lowering, "counters of the object of a damage event")),
        O::BlockPair(_) | O::AttachedTo(_) | O::AttachedToCurrentOrLastKnown(_) => {
            let read = object_refs::known(lowering, scope, object)?;
            if scope.static_value {
                scope.reads_attached_value = true;
            }
            Ok(read)
        }
        O::Query { .. } => super::super::references::object(lowering, scope, object)
            .unwrap_or_else(|| {
                let gap = super::object_property::unbound_query(object);
                Err(lowering.refuse("Expr", expr, gap))
            }),
        O::Result { .. } => super::super::references::object(lowering, scope, object)
            .unwrap_or_else(|| {
                Err(lowering.refuse("Expr", expr, object_refs::gap_in(scope, object)))
            }),
        // Each affected object would need its own value.
        O::Affected => Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("counter count of each affected object"),
        )),
        O::Primitive { .. }
        | O::AbilityHolder
        | O::Discarded
        | O::Candidate
        | O::Target { .. }
        | O::EventDestination
        | O::Chosen
        | O::Bound(_)
        | O::EventStackObject
        | O::RecipientObject { .. }
        | O::EventOther
        | O::MadeHere
        | O::ChosenBy { .. }
        | O::PairedWith(_)
        | O::SoleTargetOf(_)
        | O::Recorded { .. }
        | O::Earlier { .. }
        | O::SourceOf(_)
        | O::Scoped
        | O::RingBearer(_)
        | O::HauntedBy(_)
        | O::NthChosen { .. }
        | O::TheOther { .. }
        | O::AtEnd { .. }
        | O::AuraAfterEnchantedLeft { .. }
        | O::MoveArrivalAt { .. }
        | O::MoveArrivalFrom { .. }
        | O::CurrentCard(_)
        | O::PermanentFromCast(_)
        | O::LastLinkedExile { .. } => {
            Err(lowering.refuse("Expr", expr, object_refs::gap_in(scope, object)))
        }
    }
}

/// The counters of the one object in `object`.
fn of_one(scope: &mut Scope, object: Register, counter: Option<CounterKind>) -> Register {
    if object.value_type == ValueType::ObjectSet {
        return super::super::aggregate::counter_sum(scope, object, counter, 1);
    }
    if object.value_type != ValueType::Target {
        return query(
            scope,
            object,
            QueryKind::ObjectReferenceCounterCount,
            counter,
        );
    }
    // The object of a target value and its counters are read together, so
    // that a later move of the target leaves both before it.
    scope.emitter.require(Capability::StateQuery);
    let reference = scope.emitter.register(ValueType::Object);
    let tag = scope.emitter.register(ValueType::Int);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.read_properties(
        object,
        vec![
            Operation::Query {
                out: reference,
                kind: QueryKind::TargetObject,
                inputs: vec![object],
            },
            Operation::ConstInt {
                out: tag,
                value: runtime_tag(counter),
            },
            Operation::Query {
                out,
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs: vec![reference, tag],
            },
        ],
    );
    out
}

/// One counter query of one holder, placed before any move of the holder.
fn query(
    scope: &mut Scope,
    holder: Register,
    kind: QueryKind,
    counter: Option<CounterKind>,
) -> Register {
    scope.emitter.require(Capability::StateQuery);
    let tag = scope.emitter.register(ValueType::Int);
    scope.emitter.read_property(
        holder,
        Operation::ConstInt {
            out: tag,
            value: runtime_tag(counter),
        },
    );
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.read_property(
        holder,
        Operation::Query {
            out,
            kind,
            inputs: vec![holder, tag],
        },
    );
    out
}
