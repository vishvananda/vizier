//! Each owner makes the public choice of a library end, then arranges
//! multiple cards at each end privately (rules 101.4 and 401.4). Both
//! captures are ordered from their respective end inward.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use super::{
    EngineFault, ObjectGroupChoiceKind, ObjectGroupChoiceSpec, ObjectId, PlayerId,
    PlayerObjectAnswer, PlayersObjectSelectionInstruction, RulesQuery, Walk, accepts, choosers,
};

struct Visit<'a> {
    source: ObjectId,
    request: &'a PlayersObjectSelectionInstruction,
    remaining: std::slice::Iter<'a, PlayerObjectAnswer>,
    walk: Walk,
}

impl<'a> Visit<'a> {
    fn answer(
        &mut self,
        player: PlayerId,
        candidates: Vec<ObjectId>,
        ordered: bool,
    ) -> Result<Option<&'a [ObjectId]>, EngineFault> {
        let count =
            u32::try_from(candidates.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?;
        let choice = ObjectGroupChoiceSpec {
            source: Some(self.source),
            kind: ObjectGroupChoiceKind::LibrarySelection,
            minimum: if ordered { count } else { 0 },
            maximum: count,
            ordered,
            candidates,
        };
        let Some(answer) = self.remaining.next() else {
            self.walk.next = Some((player, choice));
            return Ok(None);
        };
        if answer.player != player || !accepts(self.request, &choice, &answer.objects) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        Ok(Some(&answer.objects))
    }
}

pub(super) fn walk(
    query: RulesQuery<'_>,
    source: ObjectId,
    request: &PlayersObjectSelectionInstruction,
) -> Result<Walk, EngineFault> {
    let mut domains = BTreeMap::<PlayerId, BTreeSet<ObjectId>>::new();
    for &object in &request.candidates {
        if let Some(owner) = query.owner(object) {
            domains.entry(owner).or_default().insert(object);
        }
    }
    let mut visit = Visit {
        source,
        request,
        remaining: request.answers.iter(),
        walk: Walk::default(),
    };
    for player in choosers(query, request) {
        let Some(domain) = domains.remove(&player) else {
            continue;
        };
        let Some(selected) = visit.answer(player, domain.iter().copied().collect(), false)? else {
            return Ok(visit.walk);
        };
        let top = selected.iter().copied().collect::<BTreeSet<_>>();
        let bottom = domain.difference(&top).copied().collect::<BTreeSet<_>>();
        for (on_top, side) in [(true, top), (false, bottom)] {
            // A token moves, but has no relative card order (rule 111.7).
            let (mut tokens, cards): (Vec<_>, Vec<_>) = side.into_iter().partition(|id| {
                query
                    .object(*id)
                    .is_some_and(crate::state::ObjectState::is_token)
            });
            if cards.len() > 1 {
                let Some(order) = visit.answer(player, cards, true)? else {
                    return Ok(visit.walk);
                };
                tokens.extend_from_slice(order);
            } else {
                tokens.extend(cards);
            }
            if on_top {
                visit.walk.chosen.extend(tokens);
            } else {
                visit.walk.unchosen.extend(tokens);
            }
        }
    }
    if visit.remaining.next().is_some() || !domains.is_empty() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(visit.walk)
}
