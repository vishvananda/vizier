//! A payment as a spell resolves that exiles the spell beside other objects.
//! The spell's own exile is taken out of the cost, and the branch of a payment
//! that was made moves the spell as it ends (rule 608.2c). No player gets
//! priority between the two.

use oracle_ir_grammar::model::ir;

use super::Payment;
use crate::oracle_node::bindings::{Extent, Resolution, Scope};

/// The cost without the exile of the resolving spell. `None` where the offer
/// has no such part, or nothing else to pay with it.
pub(super) fn split(scope: &Scope, pair: &Payment<'_>) -> Option<ir::Cost> {
    let last = pair.last && scope.extent == Extent::Whole;
    if scope.resolution != Resolution::Spell || !pair.optional || pair.negated || !last {
        return None;
    }
    let mut cost = pair.cost.clone();
    let mut found = false;
    for part in &mut cost.parts {
        let ir::CostPart::Move {
            selections,
            destination:
                ir::MovementDestination::Exile {
                    visibility: ir::ExileVisibility::FaceUp,
                    arrival,
                },
        } = part
        else {
            continue;
        };
        if !arrival.counters.is_empty() || !arrival.states.is_empty() {
            continue;
        }
        let before = selections.len();
        selections.retain(|selection| {
            selection.choose.is_some()
                || !matches!(selection.objects, ir::ObjectSet::One(ir::ObjectRef::Source))
        });
        found |= selections.len() < before;
    }
    cost.parts.retain(
        |part| !matches!(part, ir::CostPart::Move { selections, .. } if selections.is_empty()),
    );
    (found && !cost.parts.is_empty()).then_some(cost)
}
