//! "Put a counter on each creature you control. Those creatures gain
//! vigilance": the instruction names the objects as they are now, and each
//! later "those" reads that one set (rules 608.2c and 608.2h). The set is
//! held as a choice of those objects is held. The work is that of one
//! selection.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::object_domain::{self, Domain};
use super::objects::Objects;
use super::{aggregate, union_sets, zone_groups};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    noted: &ir::ObjectSet,
) -> Lowered<()> {
    // A result that no instruction can name needs no register.
    let Some(result) = scope.result.filter(|result| *result != u32::MAX) else {
        return Ok(());
    };
    // No rule makes the cursor commit an earlier move for a selection alone,
    // so no instruction before this one may change what it selects.
    let unchanged = scope.emitter.reading_initial_state()
        || scope.emitter.effects().all(aggregate::leaves_region_reads)
        || super::object_condition::read_by_cursor(scope);
    if !fixed(noted) && !unchanged {
        return Err(lowering.refuse(
            "ObjectSet",
            noted,
            NodeCapability::Engine("set read after an instruction of the same resolution"),
        ));
    }
    let (set, maximum) = match lowering.field("objects", |lowering| {
        zone_groups::lower_objects(lowering, scope, noted)
    })? {
        Objects::Set(set, maximum) => (set, maximum),
        Objects::One(object) => (union_sets::one_member(scope, object), 1),
    };
    scope.selections.insert(result, (set, maximum));
    if let ir::ObjectSet::Targets(slot) = noted
        && scope
            .bindings
            .group(slot.0)
            .is_some_and(|group| group.permanent)
    {
        scope.noted_targets.insert(result);
    }
    if on_battlefield(noted) {
        scope.chosen_results.insert(result);
    }
    Ok(())
}

/// Whether the objects of the set are decided already: a receipt, a choice,
/// a creation, an announced target or one named object.
fn fixed(objects: &ir::ObjectSet) -> bool {
    object_domain::domain(objects) == Domain::Receipt
        || matches!(
            objects,
            ir::ObjectSet::Created(_)
                | ir::ObjectSet::Selected(_)
                | ir::ObjectSet::Recorded(_)
                | ir::ObjectSet::Affected(_)
                | ir::ObjectSet::Unselected(_)
                | ir::ObjectSet::Targets(_)
        )
        || matches!(objects, ir::ObjectSet::One(object)
            if !matches!(object, ir::ObjectRef::Query { .. }))
}

/// Whether the printed set names permanents on the battlefield.
fn on_battlefield(objects: &ir::ObjectSet) -> bool {
    if let ir::ObjectSet::Matching { objects, .. } = objects {
        return on_battlefield(objects);
    }
    matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield)
                | ir::ZoneScope::Players {
                    zone: ir::EventZone::Battlefield,
                    ..
                },
            ..
        }
    )
}
