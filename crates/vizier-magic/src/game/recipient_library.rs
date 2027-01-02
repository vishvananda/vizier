//! Source-side disclosure for cards entering or leaving player libraries in the
//! active game. Library positions count from the top: position 0 is the next
//! card drawn.
use std::collections::BTreeMap;

use super::MagicEngine;
use crate::SemanticLocation;
use crate::recipient::knowledge::{KnowledgeChange, ZoneKnowledgeObservation};
use crate::state::{
    KnowledgeMask, ObjectKnowledgeGrant, RegionId, RegionReorderEvent, RegionScope,
    ZoneChangeBatch, ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};

#[path = "recipient_library_insertion.rs"]
mod insertion;

/// One card leaving or entering a player's library, as this recipient may
/// observe it. Unannotated movements conceal positions; authentic draws expose
/// the top withdrawal, and rule placement evidence supplies insertion rights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservedLibraryMove {
    pub owner: PlayerId,
    pub change: KnowledgeChange,
}

/// A batch's library movements: withdrawals against the library before the
/// batch, then insertions against each insertion step's library size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedLibraryMoves(pub Vec<ObservedLibraryMove>);

impl ObservedLibraryMoves {
    /// The source registry must supply each owner's library location.
    #[must_use]
    pub fn bind(
        &self,
        mut library: impl FnMut(PlayerId) -> Option<SemanticLocation>,
    ) -> Option<Vec<ZoneKnowledgeObservation>> {
        self.0
            .iter()
            .map(|movement| {
                let location = library(movement.owner)?;
                location
                    .container
                    .is_none()
                    .then_some(ZoneKnowledgeObservation {
                        location,
                        change: movement.change,
                    })
            })
            .collect()
    }
}

/// A reorder of part of a library whose result this recipient may not see.
/// The chooser's view of the new order arrives as separate reveals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservedLibraryReorder {
    pub owner: PlayerId,
    pub start: u32,
    pub len: u32,
}

impl ObservedLibraryReorder {
    /// The source registry must supply the owner's library location.
    #[must_use]
    pub fn bind(
        self,
        library: impl FnOnce(PlayerId) -> Option<SemanticLocation>,
    ) -> Option<ZoneKnowledgeObservation> {
        let location = library(self.owner)?;
        location
            .container
            .is_none()
            .then_some(ZoneKnowledgeObservation {
                location,
                change: KnowledgeChange::ForgetRange {
                    start: self.start,
                    len: self.len,
                    randomized: false,
                },
            })
    }
}

/// A fact a knowledge grant disclosed about a card in a player's library: a
/// `Position` when the grant covers position, otherwise `Membership`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservedLibraryReveal {
    pub owner: PlayerId,
    pub change: KnowledgeChange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipientLibraryError {
    InvalidRecipient,
    DifferentGame,
    UnsupportedDomain,
}

#[derive(Clone, Copy)]
pub(in crate::game) enum LibraryWithdrawalPosition {
    Concealed,
    DrawFromTop,
}

impl LibraryWithdrawalPosition {
    fn change(
        self,
        position: u32,
        disclosed: Option<vizier_content_magic::CardDefId>,
    ) -> Result<KnowledgeChange, RecipientLibraryError> {
        match self {
            Self::Concealed => Ok(KnowledgeChange::WithdrawUnpositioned { disclosed }),
            Self::DrawFromTop if position == 0 => Ok(KnowledgeChange::Withdraw {
                position: 0,
                disclosed,
            }),
            Self::DrawFromTop => Err(RecipientLibraryError::UnsupportedDomain),
        }
    }
}

impl MagicEngine {
    /// Redacts an engine-produced zone-change batch just after it commits. Every
    /// participant observes cards leaving or entering a library. Typed rule
    /// evidence may disclose a public insertion edge and its authorized order;
    /// unannotated movements conceal positions and private selection order. A
    /// leaving card is disclosed if this recipient can see it at its destination
    /// now; an entering card if its retained information was visible to them
    /// when it moved. A face-down card is visible only to whoever controls or
    /// knows it.
    ///
    /// This source API assumes an authentic, validated production batch and
    /// does not authenticate arbitrary supplied batches or replay old topology.
    /// # Errors
    /// Rejects nonparticipants, another game and library cards the batch moved
    /// on again before it committed.
    pub fn recipient_library_moves(
        &self,
        viewer: PlayerId,
        batch: &ZoneChangeBatch,
    ) -> Result<ObservedLibraryMoves, RecipientLibraryError> {
        self.library_moves_after(viewer, batch, LibraryWithdrawalPosition::Concealed)
    }

    /// Redacts an authentic ordinary draw. Its source positions are public
    /// top-of-library positions; rejects batches that violate that contract.
    /// # Errors
    /// Rejects foreign topology or a non-top withdrawal instead of exposing it.
    pub fn recipient_library_draws(
        &self,
        viewer: PlayerId,
        batch: &ZoneChangeBatch,
    ) -> Result<ObservedLibraryMoves, RecipientLibraryError> {
        self.library_moves_after(viewer, batch, LibraryWithdrawalPosition::DrawFromTop)
    }

    fn library_moves_after(
        &self,
        viewer: PlayerId,
        batch: &ZoneChangeBatch,
        positions: LibraryWithdrawalPosition,
    ) -> Result<ObservedLibraryMoves, RecipientLibraryError> {
        let mut sizes = self.library_sizes();
        for (region, delta) in library_deltas(&self.library_owners(), batch) {
            let size = sizes.entry(region).or_default();
            *size = size
                .checked_add_signed(-delta)
                .ok_or(RecipientLibraryError::UnsupportedDomain)?;
        }
        self.library_moves_at(viewer, batch, &sizes, positions)
    }

    /// Library moves for one event, given each library's size before it. Native
    /// indexes validate the batch; they are not evidence of recipient rights.
    pub(in crate::game) fn library_moves_at(
        &self,
        viewer: PlayerId,
        batch: &ZoneChangeBatch,
        sizes_before: &BTreeMap<RegionId, u32>,
        positions: LibraryWithdrawalPosition,
    ) -> Result<ObservedLibraryMoves, RecipientLibraryError> {
        Ok(ObservedLibraryMoves(
            self.library_moves_indexed(viewer, batch, sizes_before, positions, &BTreeMap::new())?
                .into_iter()
                .map(|(_, movement)| movement)
                .collect(),
        ))
    }

    /// Library moves with the transition each withdrawal came from; insertions
    /// follow every withdrawal and carry no transition.
    pub(in crate::game) fn library_moves_indexed(
        &self,
        viewer: PlayerId,
        batch: &ZoneChangeBatch,
        sizes_before: &BTreeMap<RegionId, u32>,
        positions: LibraryWithdrawalPosition,
        departures: &BTreeMap<ObjectId, vizier_content_magic::CardDefId>,
    ) -> Result<Vec<(Option<usize>, ObservedLibraryMove)>, RecipientLibraryError> {
        let game = self.active_game();
        if !game.players.contains_key(&viewer) {
            return Err(RecipientLibraryError::InvalidRecipient);
        }
        if batch.game != game.id {
            return Err(RecipientLibraryError::DifferentGame);
        }
        let owners = self.library_owners();
        let mut removed = BTreeMap::<RegionId, Vec<u32>>::new();
        let mut moves = Vec::new();
        for (index, transition) in batch.transitions.iter().enumerate() {
            let region = transition.from.location.region;
            let Some(player) = owners.get(&region).copied() else {
                continue;
            };
            if transition.from.location.container.is_some() {
                return Err(RecipientLibraryError::UnsupportedDomain);
            }
            let before = sizes_before
                .get(&region)
                .copied()
                .ok_or(RecipientLibraryError::UnsupportedDomain)?;
            let from_top = before
                .checked_sub(1)
                .and_then(|top| top.checked_sub(transition.from.index))
                .ok_or(RecipientLibraryError::UnsupportedDomain)?;
            let earlier = removed.entry(region).or_default();
            let shift = u32::try_from(earlier.iter().filter(|value| **value < from_top).count())
                .map_err(|_| RecipientLibraryError::UnsupportedDomain)?;
            earlier.push(from_top);
            let disclosed = transition
                .successors
                .first()
                .and_then(|successor| self.recipient_definition(viewer, successor.object.id));
            let change = positions.change(from_top - shift, disclosed)?;
            moves.push((
                Some(index),
                ObservedLibraryMove {
                    owner: player,
                    change,
                },
            ));
        }
        if matches!(positions, LibraryWithdrawalPosition::Concealed) {
            moves.sort_by_key(|(_, movement)| match movement.change {
                KnowledgeChange::WithdrawUnpositioned { disclosed } => (movement.owner, disclosed),
                _ => unreachable!("concealed withdrawal prefix"),
            });
        }
        // Each insertion lands at its index among the cards present then.
        let mut sizes = sizes_before.clone();
        for (region, count) in &removed {
            if let Some(size) = sizes.get_mut(region) {
                *size -= u32::try_from(count.len())
                    .map_err(|_| RecipientLibraryError::UnsupportedDomain)?;
            }
        }
        moves.extend(
            insertion::observe(self, viewer, batch, &sizes, &owners, departures)?
                .into_iter()
                .map(|movement| (None, movement)),
        );
        Ok(moves)
    }

    /// Each player library region and its owner in the active game.
    pub(in crate::game) fn library_owners(&self) -> BTreeMap<RegionId, PlayerId> {
        let game = self.active_game();
        game.players
            .iter()
            .filter(|(player, state)| {
                game.regions
                    .get(state.regions.library)
                    .is_some_and(|region| {
                        region.kind == ZoneKind::Library
                            && region.scope == RegionScope::Player(**player)
                    })
            })
            .map(|(player, state)| (state.regions.library, *player))
            .collect()
    }

    /// Current size of each player library in the active game.
    pub(in crate::game) fn library_sizes(&self) -> BTreeMap<RegionId, u32> {
        let game = self.active_game();
        self.library_owners()
            .into_keys()
            .filter_map(|region| {
                let size = game.regions.get(region)?.loose_objects.len();
                Some((region, u32::try_from(size).ok()?))
            })
            .collect()
    }

    /// Redacts an engine-produced reorder of part of a player library. Every
    /// participant observes which positions were reordered, not the result.
    /// # Errors
    /// Rejects nonparticipants, another game and non-library regions.
    pub fn recipient_library_reorder(
        &self,
        viewer: PlayerId,
        reorder: &RegionReorderEvent,
    ) -> Result<ObservedLibraryReorder, RecipientLibraryError> {
        let game = self.active_game();
        if !game.players.contains_key(&viewer) {
            return Err(RecipientLibraryError::InvalidRecipient);
        }
        if reorder.game != game.id {
            return Err(RecipientLibraryError::DifferentGame);
        }
        let region = game
            .regions
            .get(reorder.region)
            .filter(|region| region.kind == ZoneKind::Library)
            .ok_or(RecipientLibraryError::UnsupportedDomain)?;
        let RegionScope::Player(owner) = region.scope else {
            return Err(RecipientLibraryError::UnsupportedDomain);
        };
        let size = reorder.before.len();
        if reorder.after.len() != size {
            return Err(RecipientLibraryError::UnsupportedDomain);
        }
        let mut positions = reorder
            .affected
            .iter()
            .map(|object| {
                reorder
                    .before
                    .iter()
                    .position(|value| value == object)
                    .map(|index| size - 1 - index)
            })
            .collect::<Option<Vec<_>>>()
            .ok_or(RecipientLibraryError::UnsupportedDomain)?;
        // A card that goes to the other end moves every card between by one.
        positions.extend(
            (0..size)
                .filter(|index| reorder.before[*index] != reorder.after[*index])
                .map(|index| size - 1 - index),
        );
        let (Some(start), Some(end)) = (positions.iter().min(), positions.iter().max()) else {
            return Err(RecipientLibraryError::UnsupportedDomain);
        };
        // A non-contiguous selection forgets the covering range, which is weaker.
        Ok(ObservedLibraryReorder {
            owner,
            start: u32::try_from(*start).map_err(|_| RecipientLibraryError::UnsupportedDomain)?,
            len: u32::try_from(end - start + 1)
                .map_err(|_| RecipientLibraryError::UnsupportedDomain)?,
        })
    }

    /// Redacts an engine-produced object-knowledge grant just after it commits.
    /// Grants to another player disclose nothing to this recipient. A granted
    /// card still in a player's library yields its position from the top when
    /// the grant covers position, or a membership lower bound otherwise.
    /// # Errors
    /// Rejects nonparticipants and another game.
    pub fn recipient_library_reveals(
        &self,
        viewer: PlayerId,
        granted_to: PlayerId,
        grants: &[ObjectKnowledgeGrant],
    ) -> Result<Vec<ObservedLibraryReveal>, RecipientLibraryError> {
        let game = self.active_game();
        if !game.players.contains_key(&viewer) {
            return Err(RecipientLibraryError::InvalidRecipient);
        }
        if grants.iter().any(|grant| grant.game != game.id) {
            return Err(RecipientLibraryError::DifferentGame);
        }
        if granted_to != viewer {
            return Ok(Vec::new());
        }
        let known = KnowledgeMask(KnowledgeMask::EXISTENCE.0 | KnowledgeMask::DEFINITION.0);
        let mut positions = Vec::new();
        let mut members = BTreeMap::<(PlayerId, vizier_content_magic::CardDefId), u32>::new();
        for grant in grants.iter().filter(|grant| grant.facts.contains(known)) {
            let Some(object) = self.rules_query().object(grant.object) else {
                continue;
            };
            let region = object.location.region;
            let Some((owner, library)) = game
                .players
                .iter()
                .find(|(_, state)| state.regions.library == region)
                .map(|(owner, state)| (*owner, state.regions.library))
            else {
                continue;
            };
            let Some(definition) = self.card_definition(grant.object) else {
                continue;
            };
            if grant.facts.contains(KnowledgeMask::POSITION) && object.location.container.is_none()
            {
                let position = self
                    .library_position_from_top(library, grant.object)
                    .ok_or(RecipientLibraryError::UnsupportedDomain)?;
                positions.push(ObservedLibraryReveal {
                    owner,
                    change: KnowledgeChange::Position {
                        position,
                        definition,
                    },
                });
            } else {
                *members.entry((owner, definition)).or_default() += 1;
            }
        }
        positions.sort_by_key(|reveal| match reveal.change {
            KnowledgeChange::Position { position, .. } => (reveal.owner, position),
            _ => (reveal.owner, u32::MAX),
        });
        // Several unpositioned copies in one grant are distinct cards.
        positions.extend(members.into_iter().map(|((owner, definition), minimum)| {
            ObservedLibraryReveal {
                owner,
                change: KnowledgeChange::Membership {
                    definition,
                    minimum,
                },
            }
        }));
        Ok(positions)
    }

    fn library_position_from_top(&self, region: RegionId, object: ObjectId) -> Option<u32> {
        let objects = &self.active_game().regions.get(region)?.loose_objects;
        let index = objects.iter().position(|value| *value == object)?;
        u32::try_from(objects.len() - 1 - index).ok()
    }
}

/// Net cards added to each library by one zone-change event.
pub(in crate::game) fn library_deltas(
    owners: &BTreeMap<RegionId, PlayerId>,
    batch: &ZoneChangeBatch,
) -> BTreeMap<RegionId, i32> {
    let mut deltas = BTreeMap::<RegionId, i32>::new();
    for transition in &batch.transitions {
        if owners.contains_key(&transition.from.location.region) {
            *deltas.entry(transition.from.location.region).or_default() -= 1;
        }
        for successor in &transition.successors {
            if owners.contains_key(&successor.to.location.region) {
                *deltas.entry(successor.to.location.region).or_default() += 1;
            }
        }
    }
    deltas
}

#[cfg(test)]
#[path = "recipient_library_tests.rs"]
mod tests;
