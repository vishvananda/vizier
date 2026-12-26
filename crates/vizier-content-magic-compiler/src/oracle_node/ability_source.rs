//! "That permanent" after a counter of an ability: the permanent whose
//! ability the instruction countered or targets (rules 113.7a and 608.2h).
//!
//! An ability that left the stack still names its source. A source that is no
//! longer on the battlefield is no permanent, so the set is empty then. A
//! targeted ability can always be countered, so "countered this way" is the
//! target that is still legal.
//!
//! Work: constant for one target, and linear in an announced group.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, MAXIMUM_BOUNDED_ITEMS, Operation, QueryKind, RegionKind, Register, SelectorKind,
    ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::objects::{self, as_target};
use super::{filter, movement, object_refs};

/// Keep the slot of the ability that this counter names, for a later "this
/// way".
pub(super) fn note(scope: &mut Scope, result: u32, operation: &ir::Operation) {
    let ir::Operation::Counter { objects, .. } = operation else {
        return;
    };
    let slot = if let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 })
    | ir::ObjectSet::Targets(slot) = objects
    {
        slot.0
    } else {
        return;
    };
    // A countered spell has no permanent behind it, so the set of one that
    // can be a spell is then empty.
    if !scope.bindings.ability_slots.contains(&slot)
        && !scope.bindings.spell_or_ability_slots.contains(&slot)
    {
        return;
    }
    scope.countered_abilities.insert(result, slot);
}

/// The permanent that a reference names, as a target value.
pub(super) fn object(scope: &mut Scope, object: &ir::ObjectRef) -> Option<Register> {
    let named = if let ir::ObjectRef::SourceOf(inner) = object {
        if let ir::ObjectRef::Target { slot, index: 0 } = inner.as_ref()
            && scope.bindings.ability_slots.contains(&slot.0)
        {
            return as_permanent(scope, slot.0);
        }
        inner.as_ref()
    } else {
        object
    };
    let ir::ObjectRef::Recorded { result, .. } = named else {
        return None;
    };
    let slot = *scope.countered_abilities.get(&result.0)?;
    as_permanent(scope, slot)
}

fn as_permanent(scope: &mut Scope, slot: u16) -> Option<Register> {
    let sources = sources(scope, slot)?;
    let sole = object_refs::sole(scope, sources);
    Some(as_target(scope, sole))
}

/// "A permanent's ability is countered this way", as the number of those
/// permanents that the filter admits.
pub(super) fn count(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    let (set, printed) = if let ir::ObjectSet::Matching { objects, filter } = set {
        (objects.as_ref(), Some(filter))
    } else {
        (set, None)
    };
    let ir::ObjectSet::Recorded(result) = set else {
        return None;
    };
    let slot = *scope.countered_abilities.get(&result.0)?;
    let mut sources = sources(scope, slot)?;
    // "An ability of a permanent" says no more than the set does.
    if let Some(printed) = printed.filter(|filter| !is_of_a_permanent(filter)) {
        let reads = filter::Reads {
            computed: true,
            attached: true,
            ..filter::Reads::default()
        };
        let named = lowering.field("filter", |lowering| {
            filter::lower_reading(lowering, scope, reads, printed)
        });
        let named = match named.and_then(|named| {
            objects::select_matching(lowering, scope, sources, MAXIMUM_BOUNDED_ITEMS, named)
        }) {
            Ok(named) => named,
            Err(refused) => return Some(Err(refused)),
        };
        sources = named;
    }
    let count = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: count,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![sources],
    });
    Some(Ok(count))
}

fn is_of_a_permanent(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::AbilityOf(source)
    if matches!(source.as_ref(), ir::ObjectFilter::InZone(
        ir::ZoneScope::Shared(ir::EventZone::Battlefield),
    )))
}

/// The sources of the targeted abilities that are permanents now.
fn sources(scope: &mut Scope, slot: u16) -> Option<Register> {
    let targeted = if let Some(group) = scope.bindings.group(slot) {
        group.objects
    } else {
        let target = scope.bindings.target(slot, 0)?.register;
        let held = scope.emitter.register(ValueType::Object);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: held,
            kind: QueryKind::TargetObject,
            inputs: vec![target],
        });
        let set = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.push(Operation::AsObjectSet {
            out: set,
            input: held,
        });
        set
    };
    let sources = select(scope, SelectorKind::SourcesOfAbilities, vec![targeted]);
    let battlefield = movement::resolve_region(scope, RegionKind::Battlefield, None);
    Some(select(
        scope,
        SelectorKind::ObjectsInSetInRegion,
        vec![sources, battlefield],
    ))
}

fn select(scope: &mut Scope, selector: SelectorKind, inputs: Vec<Register>) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector,
        inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}
