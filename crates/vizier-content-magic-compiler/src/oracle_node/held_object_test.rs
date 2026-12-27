//! "If it's a creature card": a test of a card or an object that a reference
//! names and no announcement holds. The instructions that act on such a
//! reference already read it; a condition tests the same operand.
//!
//! Work: a constant number of operations, and one predicate evaluation for
//! each member of a set, which holds the cards of one reference.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, Operation, QueryKind, Register, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::references::Held;
use super::{
    event_successor, filter, flow, object_condition, object_refs, objects, references,
    result_objects,
};

/// The operand of the reference. `None` is a reference that nothing supplies.
pub(super) fn operand(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Option<Lowered<Held>> {
    // "That card" in the zone where the event put it.
    let destination = if let ir::ObjectRef::Query { objects, index: 0 } = object {
        event_successor::card_zone(scope.event_successor_zone, objects).is_some()
    } else {
        matches!(object, ir::ObjectRef::EventDestination) && scope.event_successor_zone.is_some()
    };
    if destination {
        return Some(
            object_refs::lower_object(lowering, scope, object)
                .map(|card| Held::Object(object_refs::object_of(scope, card))),
        );
    }
    // "The exiled card" of a linked ability (rule 607.2).
    if let ir::ObjectRef::Query { objects, index: 0 } = object
        && objects::cards_exiled_with_source(objects)
    {
        return Some(
            objects::lower_objects(lowering, scope, objects).map(|cards| match cards {
                objects::Objects::Set(set, _) => Held::Set(set),
                objects::Objects::One(card) => Held::Object(object_refs::object_of(scope, card)),
            }),
        );
    }
    references::held(lowering, scope, object)
}

/// "If a card is exiled this way", "if you didn't": whether the set of the
/// earlier instruction has a member (rule 608.2c). `None` is a result that
/// left no set.
pub(super) fn happened(
    scope: &mut Scope,
    condition_filter: &ir::ObjectFilter,
    object: &ir::ObjectRef,
) -> Option<Register> {
    let ir::ObjectRef::Result { result, index, .. } = object else {
        return None;
    };
    if !matches!(condition_filter, ir::ObjectFilter::Any) {
        return None;
    }
    let after = ir::ObjectRef::Result {
        result: result.clone(),
        phase: ir::ObjectPhase::After,
        index: *index,
    };
    let set = result_objects::one(scope, &after)?;
    Some(occupied(scope, set))
}

/// The condition's truth, or `None` if the reference names no operand here.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    object: &ir::ObjectRef,
    predicate_of: &ir::ObjectFilter,
) -> Option<Lowered<Register>> {
    let held = match operand(lowering, scope, object)? {
        Ok(held) => held,
        Err(refused) => return Some(Err(refused)),
    };
    Some(test(lowering, scope, condition, held, predicate_of))
}

fn test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    held: Held,
    tested: &ir::ObjectFilter,
) -> Lowered<Register> {
    let selection = lowering.field("filter", |lowering| {
        let reads = filter::Reads {
            card_subtypes: true,
            computed: true,
            source: true,
            ..filter::Reads::default()
        };
        filter::lower_reading(lowering, scope, reads, tested)
    })?;
    // A set member is read where it is, so only what a card keeps in each
    // zone is certain. One object also answers from its last known facts.
    let Some(predicate) = selection.predicate.filter(|predicate| {
        selection.zone.is_none()
            && (object_condition::card_fact(predicate)
                || matches!(held, Held::Object(_))
                    && object_condition::answers_after_leaving(predicate))
    }) else {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("facts of a tested object that no register holds"),
        ));
    };
    match held {
        Held::Object(object) => {
            flow::object_matches(lowering, scope, object, predicate, selection.inputs)
        }
        Held::Set(set) => {
            let inputs = filter::registers(lowering, scope, selection.inputs)?;
            Ok(member(scope, set, predicate, inputs))
        }
    }
}

/// Whether the set of at most one object has a member that satisfies the
/// predicate.
pub(super) fn member(
    scope: &mut Scope,
    objects: Register,
    predicate: vizier_rules::ObjectPredicate,
    inputs: Vec<Register>,
) -> Register {
    let matched = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::SelectMatching {
        out: matched,
        objects,
        predicate,
        inputs,
        maximum: 1,
    });
    occupied(scope, matched)
}

/// Whether the set has a member.
pub(super) fn occupied(scope: &mut Scope, set: Register) -> Register {
    let size = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![set],
    });
    let one = scope.emitter.constant(1);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
        left: size,
        right: one,
    });
    out
}
