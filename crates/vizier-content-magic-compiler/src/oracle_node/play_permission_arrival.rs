//! Reader of "cards in your graveyard that were put there from your library
//! this turn" and "from anywhere other than the battlefield": the engine tests
//! the arrival on the card, and the rest of the predicate on its face (rules
//! 400.7 and 601.3).

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ObjectPredicate, ObjectStateFact};

use crate::gather::Gather as _;

/// Take the tests of the arrival out of the conjuncts. A test that has no
/// reader stays and is refused with the face.
pub(super) fn split(
    conjuncts: Vec<&ir::ObjectFilter>,
) -> (Vec<&ir::ObjectFilter>, Vec<ObjectPredicate>) {
    let mut tests = Vec::new();
    let face = conjuncts
        .into_iter()
        .filter(|filter| match test(filter) {
            Some(test) => {
                tests.push(test);
                false
            }
            None => true,
        })
        .gather();
    (face, tests)
}

fn test(filter: &ir::ObjectFilter) -> Option<ObjectPredicate> {
    if let ir::ObjectFilter::Not(inner) = filter {
        return Some(ObjectPredicate::Not(Box::new(arrival(inner)?)));
    }
    arrival(filter)
}

fn arrival(filter: &ir::ObjectFilter) -> Option<ObjectPredicate> {
    // "Cards in your graveyard that were milled this turn": the engine keeps
    // the mill on the card (rule 701.17c).
    if matches!(
        filter,
        ir::ObjectFilter::History {
            event: ir::ObjectHistory::Milled,
            window: ir::ObjectWindow::ThisTurn,
        }
    ) {
        return Some(ObjectPredicate::State(ObjectStateFact::MilledThisTurn));
    }
    let ir::ObjectFilter::ArrivedThisTurn { from } = filter else {
        return None;
    };
    let fact = match from {
        None => ObjectStateFact::PutIntoGraveyardThisTurn,
        Some(ir::EventZone::Battlefield) => {
            ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
        }
        Some(ir::EventZone::Library) => ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn,
        Some(
            ir::EventZone::Graveyard
            | ir::EventZone::Hand
            | ir::EventZone::Exile
            | ir::EventZone::Stack
            | ir::EventZone::Command
            | ir::EventZone::Ante
            | ir::EventZone::Outside
            | ir::EventZone::PlanarDeck,
        ) => return None,
    };
    Some(ObjectPredicate::State(fact))
}

/// The predicate of the engine: the tests of the arrival, then the face.
pub(super) fn joined(
    mut tests: Vec<ObjectPredicate>,
    face: Option<ObjectPredicate>,
) -> Option<ObjectPredicate> {
    if tests.is_empty() {
        return face;
    }
    tests.extend(face);
    if tests.len() == 1 {
        return tests.pop();
    }
    Some(ObjectPredicate::All(tests))
}
