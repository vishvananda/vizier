//! "This artifact and your graveyard", "each creature and each creature card":
//! the objects of every part, each one once, read before the instruction that
//! acts on them (rule 608.2h). The work is linear in the members of the parts.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, Operation, QueryKind, Register, SelectorKind, ValueType};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::Objects;
use super::zone_groups;
use crate::MAXIMUM_BOUNDED_ITEMS;
use crate::gather::Gather as _;

/// The objects of a union, or of a filter over a union.
pub(super) fn united(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Objects>> {
    if let ir::ObjectSet::Union(parts) = objects {
        return Some(lower(lowering, scope, objects, parts));
    }
    let parts = distributed(objects)?;
    Some(lower(lowering, scope, objects, &parts))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    parts: &[ir::ObjectSet],
) -> Lowered<Objects> {
    let sets = lowering.each("Union", parts, |lowering, part| {
        member_set(lowering, scope, part)
    })?;
    let mut sets = sets.into_iter();
    let Some(mut all) = sets.next() else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("union of no set"),
        ));
    };
    for next in sets {
        all = pair(scope, all, next);
    }
    Ok(Objects::Set(all, MAXIMUM_BOUNDED_ITEMS))
}

/// A filter over a union keeps the matching members of each part, so each
/// part takes the filter by itself.
fn distributed(objects: &ir::ObjectSet) -> Option<Vec<ir::ObjectSet>> {
    let ir::ObjectSet::Matching { objects, filter } = objects else {
        return None;
    };
    let ir::ObjectSet::Union(parts) = objects.as_ref() else {
        return None;
    };
    Some(
        parts
            .iter()
            .map(|part| ir::ObjectSet::Matching {
                objects: Box::new(part.clone()),
                filter: filter.clone(),
            })
            .gather(),
    )
}

/// The members of either set, each one once.
pub(super) fn pair(scope: &mut Scope, first: Register, second: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectSetUnion,
        inputs: vec![first, second],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// The members of one set that is not a hidden zone, in one register.
fn member_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    part: &ir::ObjectSet,
) -> Lowered<Register> {
    if let ir::ObjectSet::One(ir::ObjectRef::Source) = part {
        // A resolving spell leaves the stack after its last instruction, so
        // no set can move it first.
        let source = match scope.resolution {
            Resolution::Activated | Resolution::Triggered => scope.source_object(),
            Resolution::Spell | Resolution::Other => None,
        };
        let Some(source) = source else {
            return Err(lowering.refuse(
                "ObjectSet",
                part,
                NodeCapability::Engine("resolving spell as a member of a set"),
            ));
        };
        return Ok(singleton(scope, source));
    }
    // A view recomputes each static value, cost and condition without the
    // hidden cards, so only an instruction selects them (rules 401.2, 402.3).
    let resolving = !matches!(scope.resolution, Resolution::Other) && !scope.emitter.reads_only();
    if !resolving && hidden_zone(part) {
        return Err(lowering.refuse(
            "ObjectSet",
            part,
            NodeCapability::Engine("count of the hidden cards that a filter describes"),
        ));
    }
    Ok(match zone_groups::lower_objects(lowering, scope, part)? {
        Objects::Set(set, _) => set,
        Objects::One(object) => one_member(scope, object),
    })
}

/// The set of one object. A target value names its object.
pub(super) fn one_member(scope: &mut Scope, object: Register) -> Register {
    let object = if object.value_type == ValueType::Target {
        let out = scope.emitter.register(ValueType::Object);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::TargetObject,
            inputs: vec![object],
        });
        out
    } else {
        object
    };
    singleton(scope, object)
}

fn singleton(scope: &mut Scope, object: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope
        .emitter
        .push(Operation::AsObjectSet { out, input: object });
    out
}

fn hidden_zone(part: &ir::ObjectSet) -> bool {
    matches!(
        part,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Hand | ir::EventZone::Library,
                ..
            },
            ..
        }
    )
}
