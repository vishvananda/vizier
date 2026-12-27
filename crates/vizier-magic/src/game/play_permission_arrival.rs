//! The permissions for the graveyard cards that arrived in a named way this
//! turn (rules 400.7 and 601.3).
//!
//! Work for one permission and one card: one lookup in the records of the turn
//! for each of at most two tests.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{StaticPlayPermission, arrival_play_predicate};
use vizier_core::ObjectId;
use vizier_rules::{ObjectPredicate, PlayPermissionCards, PlayZone};

use crate::game::evaluator::RuntimeQueries as _;
use crate::game::query::RulesQuery;
use crate::state::ObjectReference;

type Parts<'a> = (&'a [ObjectPredicate], Option<&'a ObjectPredicate>);

fn parts<'a>(row: &StaticPlayPermission<'a>) -> Option<Parts<'a>> {
    (row.permission.cards == PlayPermissionCards::ZoneCards
        && row.permission.zone == PlayZone::Graveyard)
        .then_some(row.predicate)
        .flatten()
        .and_then(arrival_play_predicate)
}

/// Whether the card arrived as the row says. A row without a test passes.
pub(super) fn names_card(
    query: RulesQuery<'_>,
    card: ObjectId,
    row: &StaticPlayPermission<'_>,
) -> bool {
    let Some((tests, _)) = parts(row) else {
        return true;
    };
    let card = ObjectReference::Live(card);
    tests.iter().all(|test| {
        let (test, expected) = if let ObjectPredicate::Not(inner) = test {
            (inner.as_ref(), false)
        } else {
            (test, true)
        };
        let ObjectPredicate::State(fact) = test else {
            return false;
        };
        query.object_has_state(&card, *fact) == Some(expected)
    })
}

/// The part of the row's predicate that reads the face of the card.
pub(super) fn face_predicate<'a>(row: &StaticPlayPermission<'a>) -> Option<&'a ObjectPredicate> {
    match parts(row) {
        Some((_, face)) => face,
        None => row.predicate,
    }
}
