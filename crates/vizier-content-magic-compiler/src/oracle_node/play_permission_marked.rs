//! Reader of "cards you own in exile with croak counters on them": the exiled
//! cards with a counter of one kind, of one side of ownership (rules 122.1
//! and 601.3). The engine tests the counter and the owner on the card, and
//! the rest of the predicate on its face.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir::counter::CounterKind as OracleCounter;
use oracle_ir_grammar::model::ir;
use vizier_rules::{CounterKind, ExileMark, IntegerComparison, ObjectPredicate};

use crate::oracle_node::context::{Lowered, Lowering};
use crate::oracle_node::vocabulary;

/// The owners, and the filters of the set: the counter test first, then the
/// filters of the card's face.
pub(super) fn zone(cards: &ir::ObjectSet) -> Option<(ExileMark, Vec<ir::ObjectFilter>)> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
        kind: ir::ObjectKind::Card | ir::ObjectKind::Any,
        filter,
    } = cards
    else {
        return None;
    };
    let parts = if let ir::ObjectFilter::AllOf(members) = filter {
        members.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut counter = None;
    let mut owner = None;
    let mut face = Vec::new();
    for part in parts {
        if counter_of(part).is_some() && counter.is_none() {
            counter = Some(part);
        } else if let Some(named) = owner_of(part)
            && owner.is_none()
        {
            owner = Some(named);
        } else {
            face.push(part.clone());
        }
    }
    face.insert(0, counter?.clone());
    Some((owner.unwrap_or(ExileMark::Any), face))
}

/// The kind of a test for at least one counter of one kind.
fn counter_of(filter: &ir::ObjectFilter) -> Option<&OracleCounter> {
    let ir::ObjectFilter::Counters {
        kind: Some(kind),
        comparison,
        value: ir::Expr::Constant(value),
    } = filter
    else {
        return None;
    };
    matches!(
        (comparison, value),
        (ir::Comparison::Greater, 0) | (ir::Comparison::GreaterOrEqual, 1)
    )
    .then_some(kind)
}

fn owner_of(filter: &ir::ObjectFilter) -> Option<ExileMark> {
    let ir::ObjectFilter::OwnedBy(players) = filter else {
        return None;
    };
    if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::Affected | ir::PlayerRef::AbilityController)
    ) {
        Some(ExileMark::Owned)
    } else if matches!(
        players,
        ir::PlayerSet::OthersThan(ir::PlayerRef::Affected | ir::PlayerRef::AbilityController)
    ) {
        Some(ExileMark::NotOwned)
    } else {
        None
    }
}

/// Take the counter test out of the conjuncts. It has no reader of a face.
pub(super) fn split(
    conjuncts: Vec<&ir::ObjectFilter>,
) -> Option<(Vec<&ir::ObjectFilter>, Option<&OracleCounter>)> {
    let mut mark = None;
    let face = conjuncts
        .into_iter()
        .filter(|filter| match counter_of(filter) {
            Some(kind) if mark.is_none() => {
                mark = Some(kind);
                false
            }
            Some(_) | None => true,
        })
        .collect();
    mark.is_some().then_some((face, mark))
}

/// The predicate of the engine: the counter test, then the face.
pub(super) fn predicate(
    lowering: &mut Lowering,
    kind: &OracleCounter,
    face: Option<ObjectPredicate>,
) -> Lowered<ObjectPredicate> {
    let kind: CounterKind = vocabulary::counter_kind(lowering, kind)?;
    let mark = ObjectPredicate::CounterCount {
        kind: Some(kind),
        comparison: IntegerComparison::GreaterThan,
        value: 0,
    };
    Ok(match face {
        Some(face) => ObjectPredicate::All(vec![mark, face]),
        None => mark,
    })
}
