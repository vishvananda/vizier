//! Costs that a payment stage cannot hold, so the program pays them.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{Scope, ir};

pub(super) fn left_to_the_program(scope: &Scope, cost: &ir::Cost) -> bool {
    // The sacrifice stage chooses from a predicate. No pool describes a named
    // object, and the object of the event is a payment in the program.
    sacrifices_named(cost)
        || sacrifices_the_event_object(scope, cost)
        // The counter stage names one kind and removes a fixed number from
        // the source, and not from a permanent that the payer chooses.
        || removes_an_unnamed_kind(cost)
        || removes_every_counter(cost)
        || matches!(
            cost.parts.as_slice(),
            [ir::CostPart::RemoveCounters { removals }]
                if super::super::cost::removes_from_chosen(removals)
        )
}

/// Whether the cost sacrifices one of the objects that dealt the damage of
/// the event, and not permanents that a predicate describes.
fn sacrifices_named(cost: &ir::Cost) -> bool {
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::Sacrifice {
            choose: Some(_),
            objects: ir::ObjectSet::Damage(_),
        }]
    )
}

fn sacrifices_the_event_object(scope: &Scope, cost: &ir::Cost) -> bool {
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::Sacrifice {
            objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
            ..
        }]
    ) && !super::super::objects::is_source(scope, &ir::ObjectRef::EventSubject)
}

fn removes_an_unnamed_kind(cost: &ir::Cost) -> bool {
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::RemoveCounters { removals }]
            if removals.iter().any(|removal| removal.kind.is_none())
    )
}

fn removes_every_counter(cost: &ir::Cost) -> bool {
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::RemoveCounters { removals }]
            if removals
                .iter()
                .any(|removal| matches!(removal.amount, ir::CounterAmount::All))
    )
}
