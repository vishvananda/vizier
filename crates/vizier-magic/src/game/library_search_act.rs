//! The act of searching a library (rule 701.23). Each path that offers cards
//! of a library to a searcher asks here whether the search happens.

use vizier_core::{ObjectId, PlayerId};

use super::prohibition::{PlayerAct, player_prohibited};
use super::query::RulesQuery;
use crate::state::{MagicEventKind, PerformedKeywordAction, ZoneKind};

/// Whether no rule stops this player's searches of libraries (rule 101.2).
/// A query that the state cannot answer stops the search.
pub(super) fn may_search(query: RulesQuery<'_>, searcher: PlayerId) -> bool {
    player_prohibited(query, searcher, PlayerAct::SearchLibraries) == Ok(false)
}

/// Takes the cards of libraries from the offer of a player who can't search
/// them. The other zones of the same search stay (rule 101.3), and the rest
/// of the effect, a shuffle too, happens. Work: one read for each card.
pub(super) fn restrict(query: RulesQuery<'_>, searcher: PlayerId, candidates: &mut Vec<ObjectId>) {
    if may_search(query, searcher) {
        return;
    }
    let libraries = query
        .participating_players()
        .into_iter()
        .filter_map(|owner| query.optional_location(ZoneKind::Library, Some(owner)))
        .collect::<Vec<_>>();
    candidates.retain(|card| {
        query
            .object(*card)
            .is_none_or(|state| !libraries.contains(&state.location))
    });
}

/// The event of one search by a player of their own library. A search that
/// does not happen has none.
pub(super) fn performed(query: RulesQuery<'_>, player: PlayerId) -> Option<MagicEventKind> {
    may_search(query, player).then(|| MagicEventKind::KeywordActionPerformed {
        game: query.address().game,
        player,
        action: PerformedKeywordAction::SearchLibrary,
        amount: 0,
        object: None,
        other: None,
    })
}
