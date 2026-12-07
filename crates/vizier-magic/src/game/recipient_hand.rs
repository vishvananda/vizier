//! Source-side disclosure for cards entering or leaving player hands in the
//! active game. Hands are unordered; a card entering from a library carries
//! that library's owner, which pairs it with the withdrawal and lets later
//! reveals of an undisclosed card attribute that withdrawal.
use std::collections::BTreeMap;

use super::MagicEngine;
use crate::SemanticLocation;
use crate::recipient::knowledge::{KnowledgeChange, ZoneKnowledgeObservation};
use crate::state::{RegionId, ZoneChangeBatch};
use vizier_core::PlayerId;

/// One card entering or leaving a player's hand, as this recipient may observe
/// it. The change is an `Enter` or a `Leave`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservedHandMove {
    pub owner: PlayerId,
    pub change: KnowledgeChange,
    /// The owner of the library an entering card came from, which pairs it
    /// with that library's withdrawal.
    pub library: Option<PlayerId>,
}

impl ObservedHandMove {
    /// Binds the hand and origin library to the stream's locations.
    #[must_use]
    pub fn bind(
        self,
        hand: impl FnOnce(PlayerId) -> Option<SemanticLocation>,
        library: impl FnOnce(PlayerId) -> Option<SemanticLocation>,
    ) -> Option<(ZoneKnowledgeObservation, Option<SemanticLocation>)> {
        let location = hand(self.owner)?;
        let origin = match self.library {
            Some(owner) => Some(library(owner)?),
            None => None,
        };
        (location.container.is_none() && origin.is_none_or(|origin| origin.container.is_none()))
            .then_some((
                ZoneKnowledgeObservation {
                    location,
                    change: self.change,
                },
                origin,
            ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipientHandError {
    InvalidRecipient,
    DifferentGame,
}

impl MagicEngine {
    /// Redacts an engine-produced zone-change batch for player hands just after
    /// it commits. A leaving card is disclosed if its retained information was
    /// visible to this recipient or it is visible at its destination now; an
    /// entering card if it is visible in hand now. A face-down card is visible
    /// only to whoever controls or knows it.
    ///
    /// This source API assumes an authentic, validated production batch.
    /// # Errors
    /// Rejects nonparticipants and another game.
    pub fn recipient_hand_moves(
        &self,
        viewer: PlayerId,
        batch: &ZoneChangeBatch,
    ) -> Result<Vec<ObservedHandMove>, RecipientHandError> {
        Ok(self
            .hand_moves_indexed(viewer, batch, &BTreeMap::new())?
            .into_iter()
            .map(|(_, movement)| movement)
            .collect())
    }

    /// Hand moves with the transition each came from.
    pub(in crate::game) fn hand_moves_indexed(
        &self,
        viewer: PlayerId,
        batch: &ZoneChangeBatch,
        departures: &BTreeMap<vizier_core::ObjectId, vizier_content_magic::CardDefId>,
    ) -> Result<Vec<(usize, ObservedHandMove)>, RecipientHandError> {
        let game = self.active_game();
        if !game.players.contains_key(&viewer) {
            return Err(RecipientHandError::InvalidRecipient);
        }
        if batch.game != game.id {
            return Err(RecipientHandError::DifferentGame);
        }
        let hands = game
            .players
            .iter()
            .map(|(player, state)| (state.regions.hand, *player))
            .collect::<BTreeMap<RegionId, PlayerId>>();
        let libraries = game
            .players
            .iter()
            .map(|(player, state)| (state.regions.library, *player))
            .collect::<BTreeMap<RegionId, PlayerId>>();
        let mut moves = Vec::new();
        for (index, transition) in batch.transitions.iter().enumerate() {
            let successor = transition.successors.first();
            if let Some(owner) = hands.get(&transition.from.location.region) {
                let disclosed = departures.get(&transition.old_object).copied().or_else(|| {
                    self.retained_definition(viewer, &transition.last_known)
                        .or_else(|| {
                            successor.and_then(|successor| {
                                self.recipient_definition(viewer, successor.object.id)
                            })
                        })
                });
                moves.push((
                    index,
                    ObservedHandMove {
                        owner: *owner,
                        change: KnowledgeChange::Leave { disclosed },
                        library: None,
                    },
                ));
            }
            for successor in &transition.successors {
                let Some(owner) = hands.get(&successor.to.location.region) else {
                    continue;
                };
                let disclosed = self.recipient_definition(viewer, successor.object.id);
                moves.push((
                    index,
                    ObservedHandMove {
                        owner: *owner,
                        change: KnowledgeChange::Enter { disclosed },
                        library: libraries.get(&transition.from.location.region).copied(),
                    },
                ));
            }
        }
        Ok(moves)
    }
}

#[cfg(test)]
#[path = "recipient_hand_tests.rs"]
mod tests;
