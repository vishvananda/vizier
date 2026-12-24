//! Selection relative to one permanent. Resolve the reference once, before
//! applying an operation to any member of the set (rules 608.2h, 611.2c).
use super::{bindings::Scope, movement, objects::Objects};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    Capability, MAXIMUM_BOUNDED_ITEMS, Operation, RegionKind, SelectorKind, ValueType,
};

pub(crate) fn is_host(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedToCurrentOrLastKnown(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
}

pub(crate) fn battlefield_union(objects: &ir::ObjectSet) -> Option<&[ir::ObjectFilter]> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AnyOf(filters),
    } = objects
    else {
        return None;
    };
    Some(filters)
}

pub(crate) fn shared_creature_types(objects: &ir::ObjectSet) -> bool {
    use ir::ObjectFilter::{AllOf, CardType as Type, SameObject, Shares};
    let Some([AllOf(filters), SameObject(attached)] | [SameObject(attached), AllOf(filters)]) =
        battlefield_union(objects)
    else {
        return false;
    };
    is_host(attached)
        && matches!(
            filters.as_slice(),
            [Type(CardType::Creature), Shares { property: ir::DistinctProperty::CreatureTypes, with }]
                | [Shares { property: ir::DistinctProperty::CreatureTypes, with }, Type(CardType::Creature)]
                if is_host(with)
        )
}

pub(crate) fn shared_color_objects(objects: &ir::ObjectSet, kind: crate::PermanentType) -> bool {
    use ir::ObjectFilter::{AllOf, Not, SameObject, Shares};
    use ir::ObjectRef::Target;

    let target = |object: &ir::ObjectRef| {
        matches!(
            object,
            Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        )
    };
    let Some(choices) = battlefield_union(objects) else {
        return false;
    };
    let ([AllOf(others), SameObject(selected)] | [SameObject(selected), AllOf(others)]) = choices
    else {
        return false;
    };
    if !target(selected) || others.len() != 3 {
        return false;
    }
    others.iter().any(|filter| matches!(filter, ir::ObjectFilter::CardType(t) if super::vocabulary::permanent_type(t)==Some(kind)))
        && others.iter().any(|filter| {
            matches!(filter, Not(excluded) if matches!(excluded.as_ref(), SameObject(object) if target(object)))
        })
        && others.iter().any(|filter| {
            matches!(filter, Shares { property: ir::DistinctProperty::Colors, with } if target(with))
        })
}

pub(super) fn select(scope: &mut Scope, objects: &ir::ObjectSet) -> Option<Objects> {
    battlefield_union(objects)?;
    let (kind, selector, reference) = if shared_creature_types(objects) {
        // The engine keeps the host itself even if it has lost its types,
        // and reads its last known information if the Aura was sacrificed.
        (
            crate::PermanentType::Creature,
            SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject,
            scope.source_object()?,
        )
    } else {
        // The selector includes the target even if colorless. It operates
        // on same-type candidates, so the target must be of that type.
        let kind = scope.bindings.first_target_type?;
        if !scope.bindings.single_permanent_target() || !shared_color_objects(objects, kind) {
            return None;
        }
        (
            kind,
            SelectorKind::ObjectsInSetTargetOrSharedColor,
            scope.bindings.target(0, 0)?.register,
        )
    };
    let region = movement::resolve_region(scope, RegionKind::Battlefield, None);
    let mask = scope.emitter.constant(i64::from(kind.runtime_bit()));
    let candidates = scope.emitter.register(ValueType::ObjectSet);
    let selected = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: candidates,
        selector: SelectorKind::ObjectsInRegionByCardType,
        inputs: vec![region, mask],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    scope.emitter.push(Operation::Select {
        out: selected,
        selector,
        inputs: vec![candidates, reference],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    Some(Objects::Set(selected, MAXIMUM_BOUNDED_ITEMS))
}

/// A set union counts a permanent once, even when it targets itself.
/// Keep the original incarnations and filter out departures before the
/// simultaneous batch. A departed source does not invalidate the target.
pub(super) fn source_and_target(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<vizier_rules::Register> {
    use ir::{
        ObjectFilter::SameObject,
        ObjectRef::{Source, Target},
        ObjectSet::One,
    };
    let selected = if let ir::ObjectSet::Union(sets) = objects {
        let ([One(Source), One(other)] | [One(other), One(Source)]) = sets.as_slice() else {
            return None;
        };
        other
    } else {
        let ([SameObject(Source), SameObject(other)] | [SameObject(other), SameObject(Source)]) =
            battlefield_union(objects)?
        else {
            return None;
        };
        other
    };
    let Target {
        slot: ir::TargetSlot(0),
        index: 0,
    } = selected
    else {
        return None;
    };
    if !scope.bindings.single_permanent_target() {
        return None;
    }
    let target = scope.bindings.target(0, 0)?.register;
    let source = scope.source_object()?;
    let object = scope.emitter.register(ValueType::Object);
    let pair = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: object,
        kind: vizier_rules::QueryKind::TargetObject,
        inputs: vec![target],
    });
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: pair,
        selector: SelectorKind::ObjectsFromPair,
        inputs: vec![source, object],
        maximum: 2,
    });
    Some(pair)
}
