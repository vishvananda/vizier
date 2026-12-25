//! "Those cards" after a move that the trigger's grouped event made: a measure
//! of the members of that event (rules 603.2c and 608.2h).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use vizier_rules::{ActionKind, Operation, ProposalKind};

use super::bindings::Scope;
use super::event_members::Crossing;

/// The expression that reads the same objects, when an event of this trigger
/// made the move that `expr` names. An earlier move of this program would be
/// the nearer referent, so there must be none.
pub(super) fn of_event(scope: &Scope, expr: &ir::Expr) -> Option<ir::Expr> {
    let ir::Expr::Earlier {
        what,
        measure,
        result: None,
        filter: None,
        by: None,
    } = expr
    else {
        return None;
    };
    let crossing = scope.event_members?.crossing()?;
    let named = match crossing {
        Crossing::Left => matches!(what, ir::EarlierObjects::LeftGraveyard),
        Crossing::Entered => matches!(what, ir::EarlierObjects::PutInGraveyard),
    };
    if !named || moved_before(scope) {
        return None;
    }
    let (property, aggregation) = match measure {
        ir::ObjectMeasure::Total(property) => (property, ir::Aggregation::Sum),
        ir::ObjectMeasure::Greatest(property) => (property, ir::Aggregation::Maximum),
        ir::ObjectMeasure::Count | ir::ObjectMeasure::Of(_) => return None,
    };
    Some(ir::Expr::Aggregate {
        objects: Box::new(ir::ObjectSet::EventGroup),
        property: property.clone(),
        aggregation,
    })
}

/// Whether this program already moved something: a record of a move, or an
/// emitted operation that can move an object.
fn moved_before(scope: &Scope) -> bool {
    !scope.movers.is_empty()
        || !scope.batch_moves.is_empty()
        || !scope.moved_objects.is_empty()
        || !scope.transition_producers.is_empty()
        || !scope.transitions_after.is_empty()
        || !scope.sacrificed.is_empty()
        || !scope.hidden_moves.is_empty()
        || scope.destroyed.is_some()
        || scope.emitter.effects().any(can_move)
}

/// A token creation, the once-each-turn mark and the reads move no card. Any
/// other action may. One visit of the operation and its blocks.
fn can_move(operation: &Operation) -> bool {
    if let Operation::ProposeEvent { kind, .. } | Operation::ProposeEventWithResult { kind, .. } =
        operation
    {
        return matches!(
            kind,
            ProposalKind::ZoneMove | ProposalKind::DestroyObjects | ProposalKind::Discard
        );
    }
    if let Operation::ApplyAction { kind, .. } = operation {
        return *kind != ActionKind::TakeAbilityAction;
    }
    matches!(
        operation,
        Operation::ProposeZoneMoveThen { .. } | Operation::PayCost { .. }
    ) || vizier_rules::register_flow::blocks(operation)
        .into_iter()
        .any(|block| block.iter().any(can_move))
}

#[cfg(test)]
mod tests {
    use super::super::event_members::Members;
    use super::*;

    fn scope(crossing: Option<Crossing>) -> Scope {
        Scope {
            event_members: Some(Members::crossed(crossing)),
            ..Scope::default()
        }
    }

    fn reads(scope: &Scope, what: &ir::EarlierObjects) -> bool {
        let measured = ir::Expr::Earlier {
            what: what.clone(),
            measure: ir::ObjectMeasure::Greatest(ir::Property::ManaValue),
            result: None,
            filter: None,
            by: None,
        };
        of_event(scope, &measured).is_some()
    }

    /// The members answer only for the graveyard move of their event, and
    /// only while the program has made no nearer move (CR 608.2c).
    #[test]
    fn a_graveyard_measure_needs_the_move_of_the_event() {
        let left = ir::EarlierObjects::LeftGraveyard;
        let entered = ir::EarlierObjects::PutInGraveyard;
        assert!(reads(&scope(Some(Crossing::Left)), &left));
        assert!(reads(&scope(Some(Crossing::Entered)), &entered));
        assert!(!reads(&scope(Some(Crossing::Left)), &entered));
        assert!(!reads(&scope(Some(Crossing::Entered)), &left));
        // Attackers and entering permanents crossed no graveyard.
        assert!(!reads(&scope(None), &left));
        assert!(!reads(&scope(None), &entered));
        let mut moved = scope(Some(Crossing::Left));
        moved.movers.insert(0);
        assert!(!reads(&moved, &left));
        let mut proposed = scope(Some(Crossing::Left));
        proposed.emitter.push(Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: Vec::new(),
        });
        assert!(!reads(&proposed, &left));
    }
}
