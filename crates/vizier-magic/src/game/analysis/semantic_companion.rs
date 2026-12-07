//! Public companion captures bind physical roles without exporting arena IDs
//! or the rest of either player's sideboard.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::{CardComponentId, ObjectReference};
use crate::{MagicEngine, SemanticObjectReference, SimulationError};
use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticComponentReference {
    OutsideGame {
        player: PlayerId,
        definition: CardDefId,
    },
    Object {
        object: SemanticObjectReference,
        index: u32,
    },
}

pub(super) fn export(
    engine: &MagicEngine,
    component: CardComponentId,
    mut object: impl FnMut(&ObjectReference) -> Result<SemanticObjectReference, SimulationError>,
) -> Result<SemanticComponentReference, SimulationError> {
    let card = engine
        .state
        .components
        .get(component)
        .ok_or(SimulationError::InvalidObservation)?;
    if let Some(id) = card.current_object {
        let index = engine
            .state
            .objects()
            .get(id)
            .and_then(|object| object.representation.card_like())
            .and_then(|card| card.components().iter().position(|id| *id == component))
            .ok_or(SimulationError::InvalidObservation)?;
        return Ok(SemanticComponentReference::Object {
            object: object(&ObjectReference::Live(id))?,
            index: u32::try_from(index).map_err(|_| SimulationError::WorkBudget)?,
        });
    }
    let (game, player) = engine
        .state
        .outside_component_pool(engine.state.active_game_id(), component)
        .ok_or(SimulationError::InvalidObservation)?;
    if game != engine.state.active_game_id() {
        return Err(SimulationError::IncompleteKnowledge);
    }
    Ok(SemanticComponentReference::OutsideGame {
        player,
        definition: card.definition,
    })
}

pub(super) fn restore(
    engine: &MagicEngine,
    value: &SemanticComponentReference,
    mut object: impl FnMut(&SemanticObjectReference) -> Result<ObjectReference, SimulationError>,
) -> Result<CardComponentId, SimulationError> {
    match value {
        SemanticComponentReference::OutsideGame { player, definition } => engine
            .active_game()
            .players
            .get(player)
            .ok_or(SimulationError::InvalidObservation)?
            .outside_game
            .iter()
            .find(|component| engine.component_definition(**component) == Some(*definition))
            .copied()
            .ok_or(SimulationError::IncompleteKnowledge),
        SemanticComponentReference::Object {
            object: reference,
            index,
        } => {
            let id = match object(reference)? {
                ObjectReference::Live(id) => id,
                ObjectReference::LastKnown(_) => return Err(SimulationError::IncompleteKnowledge),
            };
            engine
                .state
                .objects()
                .get(id)
                .and_then(|object| object.representation.card_like())
                .and_then(|card| card.components().get(*index as usize))
                .copied()
                .ok_or(SimulationError::InvalidObservation)
        }
    }
}
