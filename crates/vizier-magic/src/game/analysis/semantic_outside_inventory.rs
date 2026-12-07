//! The recipient's own current outside-game definitions, without any
//! component identity or another player's private inventory.

use crate::{MagicEngine, SimulationError};
use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;

pub(super) fn export(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> Result<Vec<CardDefId>, SimulationError> {
    let owner = engine
        .active_game()
        .players
        .get(&viewer)
        .ok_or(SimulationError::InvalidObservation)?;
    let domain = engine.cost_query_regions.as_deref();
    if domain.is_some_and(|domain| {
        !domain.matches(engine.match_id(), engine.state.active_flow_address())
    }) {
        return Err(SimulationError::IncompleteKnowledge);
    }
    if owner.outside_game.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(SimulationError::WorkBudget);
    }
    let mut cards = owner
        .outside_game
        .iter()
        .filter(|component| !domain.is_some_and(|domain| domain.excludes_outside(**component)))
        .map(|component| {
            engine
                .component_definition(*component)
                .ok_or(SimulationError::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    cards.sort_unstable();
    Ok(cards)
}
