//! "Counter all other spells", "exile all other spells and counter all
//! abilities": the objects of the stack that a description names, read once
//! as the instruction happens (rules 405.5, 608.2c and 701.6a).
//!
//! "Countered this way" is the number of them that can be countered, which is
//! read just before (rule 701.6a: the others stay).
//!
//! Work: one selection of the stack and one pass of the filter.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, ObjectPredicate, Operation, QueryKind,
    RegionKind, Register, SelectorKind, StackFact, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{filter, movement, objects, operation};

/// What the set of one instruction names.
struct Swept<'a> {
    kind: Option<StackFact>,
    filter: &'a ir::ObjectFilter,
}

fn swept(objects: &ir::ObjectSet) -> Option<Swept<'_>> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
        kind,
        filter,
    } = objects
    else {
        return None;
    };
    let kind = match kind {
        ir::ObjectKind::Spell => Some(StackFact::Spell),
        ir::ObjectKind::Ability => Some(StackFact::Ability),
        // The stack holds spells and abilities only (rule 405.1).
        ir::ObjectKind::Any => None,
        ir::ObjectKind::Permanent | ir::ObjectKind::Card => return None,
    };
    Some(Swept { kind, filter })
}

/// Lower "counter all ...". `None` is another set of objects.
pub(super) fn counter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    node: &ir::Operation,
    objects: &ir::ObjectSet,
    plain: bool,
) -> Option<Lowered<()>> {
    let swept = swept(objects)?;
    if !plain {
        let gap = NodeCapability::Engine("another destination of countered spells");
        return Some(Err(lowering.refuse("Operation", node, gap)));
    }
    Some(members(lowering, scope, &swept).map(|set| {
        let count = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: count,
            kind: QueryKind::CounterableCount,
            inputs: vec![set],
        });
        scope.swept_now = Some(count);
        leave(scope, set, true);
    }))
}

/// Lower "exile all spells". `None` is another instruction.
pub(super) fn exile(
    lowering: &mut Lowering,
    scope: &mut Scope,
    node: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::Move {
        objects,
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        qualifiers,
    } = node
    else {
        return None;
    };
    let swept = swept(objects)?;
    // An ability is countered and not exiled.
    if swept.kind != Some(StackFact::Spell)
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
    {
        let gap = NodeCapability::Engine("changed exile of the objects of the stack");
        return Some(Err(lowering.refuse("Operation", node, gap)));
    }
    Some(members(lowering, scope, &swept).map(|set| leave(scope, set, false)))
}

/// "A spell or ability countered this way" as a number.
pub(super) fn countered(scope: &Scope, set: &ir::ObjectSet) -> Option<Register> {
    let ir::ObjectSet::Recorded(result) = set else {
        return None;
    };
    scope.swept.get(&result.0).copied()
}

fn members(lowering: &mut Lowering, scope: &mut Scope, swept: &Swept<'_>) -> Lowered<Register> {
    let region = movement::resolve_region(scope, RegionKind::Stack, None);
    let mut set = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: set,
        selector: SelectorKind::ObjectsInRegion,
        inputs: vec![region],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    if let Some(kind) = swept.kind {
        let kind = filter::Filter {
            predicate: Some(ObjectPredicate::OnStack(kind)),
            inputs: Vec::new(),
            zone: None,
        };
        set = objects::select_matching(lowering, scope, set, MAXIMUM_BOUNDED_ITEMS, kind)?;
    }
    let reads = filter::Reads {
        computed: true,
        source: true,
        stack: true,
        on_stack: true,
        ..filter::Reads::default()
    };
    // "Each other spell": the resolving object never leaves by the sweep.
    let mut others = Vec::new();
    printed_parts(swept.filter, &mut others);
    let others = match <[_; 1]>::try_from(others) {
        Ok([one]) => one,
        Err(parts) if parts.is_empty() => return Ok(set),
        Err(parts) => ir::ObjectFilter::AllOf(parts),
    };
    let named = lowering.field("filter", |lowering| {
        filter::lower_reading(lowering, scope, reads, &others)
    })?;
    objects::select_matching(lowering, scope, set, MAXIMUM_BOUNDED_ITEMS, named)
}

/// The parts of a filter that are not "other than this spell".
fn printed_parts(filter: &ir::ObjectFilter, parts: &mut Vec<ir::ObjectFilter>) {
    if let ir::ObjectFilter::AllOf(all) = filter {
        for part in all {
            printed_parts(part, parts);
        }
    } else if !matches!(filter, ir::ObjectFilter::Any) && !is_other(filter) {
        parts.push(filter.clone());
    }
}

fn is_other(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::Not(part)
        if matches!(part.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Source)))
}

fn leave(scope: &mut Scope, set: Register, counter: bool) {
    let by_counter = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: by_counter,
        value: counter,
    });
    operation::apply(
        scope,
        ActionKind::SweepStackObjects,
        vec![set, by_counter],
        MAXIMUM_BOUNDED_ITEMS,
    );
}
