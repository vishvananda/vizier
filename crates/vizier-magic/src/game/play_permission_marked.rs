//! The permissions for the exiled cards that have a counter of one kind, of
//! the owners that the permission names (rules 122.1 and 601.3).
//!
//! Work for one permission and one card: one counter lookup and one owner
//! comparison.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{StaticPlayPermission, marked_play_predicate};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ExileMark, ObjectPredicate, PlayPermissionCards};

use crate::game::query::RulesQuery;
use crate::state::GameInt;

/// Whether the permission finds its cards by a counter.
pub(super) fn is_mark(cards: PlayPermissionCards) -> bool {
    match cards {
        PlayPermissionCards::Marked(_) => true,
        PlayPermissionCards::OwnCard
        | PlayPermissionCards::ZoneCards
        | PlayPermissionCards::Granted
        | PlayPermissionCards::ExiledWith(_) => false,
    }
}

/// Whether the card can be a marked card at all: it has a counter.
pub(super) fn may_name(query: RulesQuery<'_>, card: ObjectId) -> bool {
    query
        .object(card)
        .is_some_and(|row| !row.counters.is_empty())
}

/// Whether a row for marked cards names `card` for `player`. Every other row
/// names its cards elsewhere, so it passes.
pub(super) fn names_card(
    query: RulesQuery<'_>,
    player: PlayerId,
    card: ObjectId,
    row: &StaticPlayPermission<'_>,
) -> bool {
    let PlayPermissionCards::Marked(mark) = row.permission.cards else {
        return true;
    };
    let Some((kind, _)) = row.predicate.and_then(marked_play_predicate) else {
        return false;
    };
    let owned = query.owner(card) == Some(player);
    let mark_applies = match mark {
        ExileMark::Owned => owned,
        ExileMark::NotOwned => !owned,
        ExileMark::Any => true,
    };
    let kind = crate::game::source_counter::kind_id(kind);
    mark_applies
        && query.object(card).is_some_and(|object| {
            object
                .counters
                .get(&kind)
                .is_some_and(|count| *count > GameInt::ZERO)
        })
}

/// The part of the row's predicate that reads the face of the card.
pub(super) fn face_predicate<'a>(row: &StaticPlayPermission<'a>) -> Option<&'a ObjectPredicate> {
    match row.permission.cards {
        PlayPermissionCards::Marked(_) => row
            .predicate
            .and_then(marked_play_predicate)
            .and_then(|(_, face)| face),
        PlayPermissionCards::OwnCard
        | PlayPermissionCards::ZoneCards
        | PlayPermissionCards::Granted
        | PlayPermissionCards::ExiledWith(_) => super::arrival::face_predicate(row),
    }
}
