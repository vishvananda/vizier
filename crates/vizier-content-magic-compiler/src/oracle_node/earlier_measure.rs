//! Measures of the cards that an earlier instruction moved or revealed,
//! or that a trigger observed (rules 400.7, 603.2c and 608.2h).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, ObjectPredicate, Operation, ProposalKind,
    QueryKind, Register, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::event_members::Crossing;
use super::values::query_int;

/// Read only a measure with a uniquely identified object or group.
/// `None` leaves the referring expression with its typed refusal.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Option<Lowered<Register>> {
    if let ir::Expr::Earlier {
        what: ir::EarlierObjects::Revealed,
        measure: ir::ObjectMeasure::Count,
        result: None,
        filter: None,
        by: Some(by),
    } = expr
    {
        return Some(revealed_by(lowering, scope, expr, by));
    }
    if let ir::Expr::Earlier {
        what: ir::EarlierObjects::Revealed,
        measure: ir::ObjectMeasure::Total(ir::Property::ManaValue),
        // The program has one reveal, so a named result is that one.
        result: _,
        filter: None,
        by: None,
    } = expr
        && let Some(cards) = scope.revealed_tops
        && one_reveal(scope)
    {
        // Rule 202.3. Work: one pass over the revealed cards.
        return Some(Ok(super::aggregate::total(
            scope,
            cards,
            vizier_rules::ObjectNumber::ManaValue,
            vizier_rules::ObjectReduction::Sum,
        )));
    }
    if let ir::Expr::Earlier {
        what,
        measure: ir::ObjectMeasure::Of(property),
        result: None,
        filter: None,
        by: None,
    } = expr
        && let Some(card) =
            super::card_sets::named_card(scope, what).or_else(|| single_exile(scope, what))
    {
        return Some(super::values::object_property::of_named_card(
            lowering, scope, expr, property, card,
        ));
    }
    if let ir::Expr::Earlier {
        what: ir::EarlierObjects::Returned,
        measure: ir::ObjectMeasure::Count,
        result: Some(result),
        filter: None,
        by: by @ (None | Some(ir::PlayerRef::AbilityController)),
    } = expr
        && let Some(count) = returned(scope, result.0, by.is_some())
    {
        return Some(Ok(count));
    }
    if let ir::Expr::Earlier {
        what: ir::EarlierObjects::PutInGraveyard,
        measure: ir::ObjectMeasure::Of(ir::Property::ManaValue),
        result: None,
        filter: None,
        by: None,
    } = expr
        && let Some(value) = graveyard_mana_value(scope)
    {
        return Some(Ok(value));
    }
    let read = of_event(scope, expr)?;
    Some(super::values::lower_int(lowering, scope, &read))
}

/// A single card was put into a graveyard. The value of this *new*
/// object is still available if it left (rules 202.3 and 608.2h).
/// Any subsequent action on the card tests that same parameter for
/// actual presence with `event_successor::read` (rule 400.7).
fn graveyard_mana_value(scope: &mut Scope) -> Option<Register> {
    if !scope.graveyard_arrival
        || scope.event_successor_zone != Some(crate::AbilityZone::Graveyard)
        || scope.event_members.is_some()
        || moved_before(scope)
    {
        return None;
    }
    let card = super::event_successor::arrived_card(scope)?;
    scope.emitter.require(Capability::StateQuery);
    Some(query_int(scope, QueryKind::ObjectManaValue, card))
}

/// An unqualified "the exiled card" needs a unique move of one card.
/// Use the same live, region-checked arrival as the condition. Other moves
/// (including unnumbered ones) can supply a different referent, and a
/// closed branch cannot supply a register here (rules 400.7j and 608.2h).
fn single_exile(scope: &mut Scope, what: &ir::EarlierObjects) -> Option<Register> {
    if !matches!(what, ir::EarlierObjects::Exiled) || scope.batch_moves.len() != 1 {
        return None;
    }
    let (&result, producer) = scope.batch_moves.first_key_value()?;
    let (arrivals, _) = producer.receipt?;
    if scope.emitter.after_load(arrivals).is_none()
        || scope
            .emitter
            .effects()
            .filter(|op| can_move(op))
            .take(2)
            .count()
            != 1
    {
        return None;
    }
    super::move_results::exiled_card(scope, result)
}

/// "For each card returned to your hand this way": the cards that the move of
/// `result` put into a hand, and with `own`, into the hand of the controller
/// (rule 400.3). Work: one pass over the arrivals.
fn returned(scope: &mut Scope, result: u32, own: bool) -> Option<Register> {
    if !super::performed::to_hand(scope, result) {
        return None;
    }
    let mut arrived = super::performed::hand_cards(scope, result)?;
    if own {
        let player = scope.controller();
        let theirs = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::SelectMatching {
            out: theirs,
            objects: arrived,
            predicate: ObjectPredicate::OwnedBy(0),
            inputs: vec![player],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        arrived = theirs;
    }
    Some(query_int(scope, QueryKind::ObjectSetSize, arrived))
}

/// The expression that reads the same objects, when an event of this trigger
/// made the move that `expr` names. An earlier move of this program would be
/// the nearer referent, so there must be none.
fn of_event(scope: &Scope, expr: &ir::Expr) -> Option<ir::Expr> {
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

/// Whether the program revealed once, so "revealed this way" names that
/// reveal.
fn one_reveal(scope: &Scope) -> bool {
    let reveals = scope.emitter.effects().filter(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Reveal,
                ..
            }
        )
    });
    reveals.count() == 1
}

/// "For each card they revealed this way": the cards of the player of this
/// visit among those that the players of an earlier loop revealed. A second
/// reveal of the program would be the nearer referent. Work: one pass over
/// the revealed cards for each player.
fn revealed_by(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    by: &ir::PlayerRef,
) -> Lowered<Register> {
    let one = one_reveal(scope);
    let visited = scope
        .loop_player
        .filter(|(binding, _)| matches!(by, ir::PlayerRef::Bound(id) if id.0 == *binding));
    let (Some(revealed), Some((_, player)), true) = (scope.revealed_by_each, visited, one) else {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("measure of cards that an earlier instruction or cost revealed"),
        ));
    };
    let theirs = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::SelectMatching {
        out: theirs,
        objects: revealed,
        predicate: ObjectPredicate::OwnedBy(0),
        inputs: vec![player],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    Ok(query_int(scope, QueryKind::ObjectSetSize, theirs))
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

    #[test]
    fn a_graveyard_value_needs_one_observed_arrival_and_reuses_its_reference() {
        let mut observed = Scope {
            event_successor_zone: Some(crate::AbilityZone::Graveyard),
            ..Scope::default()
        };
        // A possible destination alone does not establish this fact.
        assert!(graveyard_mana_value(&mut observed).is_none());
        observed.graveyard_arrival = true;
        observed.event_members = Some(Members::crossed(Some(Crossing::Entered)));
        assert!(graveyard_mana_value(&mut observed).is_none());
        observed.event_members = None;
        let value = graveyard_mana_value(&mut observed).unwrap();
        let card = super::super::event_successor::parameter(&mut observed);
        assert!(observed.emitter.effects().any(|op| matches!(
            op, Operation::Query { kind: QueryKind::ObjectManaValue, inputs, out }
                if inputs.as_slice() == [card] && *out == value
        )));
        observed.movers.insert(1);
        assert!(graveyard_mana_value(&mut observed).is_none());
    }

    #[test]
    fn single_exile_needs_one_live_unambiguous_move() {
        use super::super::move_results::{Moved, Producer};
        use vizier_rules::{RegionKind, SelectorKind};

        let mut scope = Scope::default();
        let what = ir::EarlierObjects::Exiled;
        assert!(single_exile(&mut scope, &what).is_none());
        let cards = scope.emitter.register(ValueType::ObjectSet);
        let exile = scope.emitter.register(ValueType::Region);
        let player = scope.emitter.register(ValueType::Player);
        let (operations, arrivals) = scope
            .emitter
            .move_arrivals(cards, exile, player, None)
            .unwrap();
        scope.batch_moves.insert(
            3,
            Producer {
                moved: Moved::Exiled,
                receipt: Some((arrivals, exile)),
                one: false,
                own_mill: false,
                several_graveyards: false,
            },
        );
        scope.emitter.open_block();
        for operation in operations {
            scope.emitter.push(operation);
        }
        // An "Of" measure has no specified reduction over several cards.
        assert!(single_exile(&mut scope, &what).is_none());
        scope.batch_moves.get_mut(&3).unwrap().one = true;
        assert!(single_exile(&mut scope, &ir::EarlierObjects::Milled).is_none());
        let card = single_exile(&mut scope, &what).unwrap();
        assert!(matches!(
            scope.emitter.current_block().last(),
            Some(Operation::Select {
                out, selector: SelectorKind::ObjectsInSetInRegion, inputs, maximum: 1
            }) if *out == card && inputs[0] == arrivals
        ));
        assert!(scope.emitter.current_block().iter().any(|op| matches!(
            op,
            Operation::ResolveRegion {
                kind: RegionKind::Exile,
                owner: None,
                ..
            }
        )));
        // An unnumbered move is absent from the map but makes the read ambiguous.
        scope.emitter.push(Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![cards, exile, player],
        });
        assert!(single_exile(&mut scope, &what).is_none());
        let _ = scope.emitter.close_block();
        assert!(single_exile(&mut scope, &what).is_none());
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
