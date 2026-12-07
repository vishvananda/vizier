//! Source-side disclosure for a player-library shuffle in the active game.
use super::MagicEngine;
use crate::SemanticLocation;
use crate::recipient::knowledge::{KnowledgeChange, ZoneKnowledgeObservation};
use crate::state::{RegionScope, RegionShuffleEvent, ZoneKind};
use vizier_core::PlayerId;

/// An observable operation, not the resulting order or current inspection rights.
/// Bind its public owner to the stream's existing library location before delivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservedLibraryShuffle {
    pub owner: PlayerId,
}

impl ObservedLibraryShuffle {
    /// The source registry must supply the library location for this owner.
    #[must_use]
    pub fn bind(
        self,
        library: impl FnOnce(PlayerId) -> Option<SemanticLocation>,
    ) -> Option<ZoneKnowledgeObservation> {
        let location = library(self.owner)?;
        if location.container.is_some() {
            return None;
        }
        Some(ZoneKnowledgeObservation {
            location,
            change: KnowledgeChange::RandomizeOrder,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipientShuffleError {
    InvalidRecipient,
    DifferentGame,
    UnsupportedDomain,
}

impl MagicEngine {
    /// Redacts an engine-produced shuffle at the matching active-game boundary.
    /// Every participant can observe a player shuffling that game's library,
    /// independently of who can inspect its contents. Internal event visibility
    /// labels apply to the private payload, not this physical operation.
    ///
    /// This source API assumes an authentic, validated production event. It does
    /// not authenticate arbitrary supplied events, replay old topology, or export
    /// a complete batch. Run it while the event's game topology is still active.
    /// # Errors
    /// Rejects nonparticipants, another game and non-player-library domains.
    pub fn recipient_library_shuffle(
        &self,
        viewer: PlayerId,
        shuffle: &RegionShuffleEvent,
    ) -> Result<ObservedLibraryShuffle, RecipientShuffleError> {
        let game = self.active_game();
        if !game.players.contains_key(&viewer) {
            return Err(RecipientShuffleError::InvalidRecipient);
        }
        if shuffle.game != game.id {
            return Err(RecipientShuffleError::DifferentGame);
        }
        let region = game
            .regions
            .get(shuffle.region)
            .filter(|region| region.kind == ZoneKind::Library)
            .ok_or(RecipientShuffleError::UnsupportedDomain)?;
        let RegionScope::Player(owner) = region.scope else {
            return Err(RecipientShuffleError::UnsupportedDomain);
        };
        if !game.players.contains_key(&owner) {
            return Err(RecipientShuffleError::UnsupportedDomain);
        }
        Ok(ObservedLibraryShuffle { owner })
    }
}

#[cfg(test)]
#[path = "recipient_shuffle_tests.rs"]
mod tests;
