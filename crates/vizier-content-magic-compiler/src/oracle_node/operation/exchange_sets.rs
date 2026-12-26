//! "You and target opponent each gain control of all creatures the other
//! controls" (rule 701.12b): both sets are taken before either control
//! changes, then each set goes to the other player.
//!
//! Work: two selections of the permanents and one union.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::super::bindings::{Prepared, Scope};
use super::super::context::{Lowered, Lowering};
use super::super::{continuous, objects, union_sets};

/// A binding of this lowering, which no sentence of the card names.
const SIDE: u32 = 0;

pub(super) fn control(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    (kind, filter): (&ir::ObjectKind, &ir::ObjectFilter),
    other: &ir::PlayerRef,
    until: &ir::Duration,
) -> Lowered<()> {
    let controller = ir::PlayerRef::AbilityController;
    // Each side: whose permanents move, and to whom.
    let sides = [(&controller, other), (other, &controller)];
    let mut sets = Vec::with_capacity(sides.len());
    for (from, _) in sides {
        let members = ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: kind.clone(),
            filter: ir::ObjectFilter::AllOf(vec![
                filter.clone(),
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(from.clone())),
            ]),
        };
        let set = lowering.field("first", |lowering| {
            objects::lower_objects(lowering, scope, &members)
        })?;
        sets.push(set.into_set(scope));
    }
    let affected = union_sets::pair(scope, sets[0].0, sets[1].0);
    // The two creations are one instruction: neither names the set alone.
    let result = scope.result.take();
    for ((_, to), (set, maximum)) in sides.into_iter().zip(sets) {
        let held = scope.prepared_set.replace(Prepared {
            binding: SIDE,
            set,
            maximum,
            permanents: true,
            read: false,
        });
        let created = continuous::create(
            lowering,
            scope,
            operation,
            &continuous::Effect {
                source: &ir::ObjectRef::Source,
                affected: &ir::EffectSubjects::Objects(ir::ObjectSet::Prepared(ir::SelectionId(
                    SIDE,
                ))),
                changes: &[ir::Change::SetController(to.clone())],
                duration: until,
                evaluation: &ir::EffectEvaluation::Snapshot,
            },
        );
        scope.prepared_set = held;
        if let Err(refused) = created {
            scope.result = result;
            return Err(refused);
        }
    }
    scope.result = result;
    // "Those creatures" are the creatures of both sides.
    objects::record_affected(
        scope,
        &objects::Objects::Set(affected, vizier_rules::MAXIMUM_BOUNDED_ITEMS),
    );
    Ok(())
}
