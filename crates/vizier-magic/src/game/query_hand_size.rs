//! The number of cards, rather than all objects, in a player's hand.
use super::RulesQuery;
use crate::game::evaluator::RuntimeQueries as _;
use crate::state::ZoneKind;
use vizier_core::PlayerId;

/// One pass over the hand; a non-card copy awaits state-based actions there.
pub(super) fn cards(query: &RulesQuery<'_>, player: PlayerId) -> Option<i64> {
    query.player(player)?;
    let hand = query.location(ZoneKind::Hand, Some(player));
    let count = query.region_object_count(hand)?;
    let noncards = query
        .rules_objects_in(hand)
        .filter(|object| {
            query
                .object(*object)
                .is_some_and(crate::state::ObjectState::is_token)
        })
        .count();
    if noncards > 0 && query.cost_regions.is_some_and(|domain| domain.has(hand)) {
        return None;
    }
    count.checked_sub(i64::try_from(noncards).ok()?)
}
