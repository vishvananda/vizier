//! Redacts one committed batch into a recipient's knowledge records, in event
//! order. Positions use each library's size before the event, reconstructed by
//! walking the batch backwards from the committed state.
use std::collections::{BTreeMap, BTreeSet};

use super::MagicEngine;
use super::recipient_library::LibraryWithdrawalPosition;
use super::recipient_library::library_deltas;
use crate::recipient::knowledge::KnowledgeChange;
use crate::recipient::knowledge_batch::{KnowledgeBatch, KnowledgeRecord};
use crate::state::{CommittedBatch, MagicEventKind, RegionId, ZoneChangeBatch};
use vizier_core::PlayerId;

#[path = "recipient_knowledge_creation.rs"]
mod creation;

#[path = "recipient_knowledge_transfer.rs"]
mod transfer;
pub(in crate::game) use transfer::{
    departures as transfer_departures, remembered as remembered_transfers,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipientStreamError {
    InvalidRecipient,
    DifferentGame,
    UnsupportedDomain,
}

fn zone_batch(kind: &MagicEventKind) -> Option<&ZoneChangeBatch> {
    match kind {
        MagicEventKind::CardsDrawn { cards, .. } => Some(cards),
        MagicEventKind::ZoneChanged(batch) => Some(batch),
        _ => None,
    }
}

impl MagicEngine {
    /// Redacts the batch that just committed into this recipient's library and
    /// hand records. Run it before the next batch commits. A reveal of a card
    /// whose library a later event in the batch touches becomes a membership
    /// bound, because its final position is not its position when revealed.
    ///
    /// This source API assumes an authentic, validated production batch.
    /// # Errors
    /// Rejects nonparticipants, events of another game and library regions the
    /// source adapters cannot place.
    pub fn recipient_knowledge_batch(
        &self,
        viewer: PlayerId,
        batch: &CommittedBatch,
    ) -> Result<KnowledgeBatch, RecipientStreamError> {
        if !self.active_game().players.contains_key(&viewer) {
            return Err(RecipientStreamError::InvalidRecipient);
        }
        let owners = self.library_owners();
        let mut sizes = self.library_sizes();
        let mut before = vec![BTreeMap::new(); batch.events.len()];
        let mut touched = vec![BTreeSet::<RegionId>::new(); batch.events.len()];
        let mut later = BTreeSet::new();
        for (index, event) in batch.events.iter().enumerate().rev() {
            touched[index].clone_from(&later);
            let regions = match &event.kind {
                MagicEventKind::RegionShuffled(shuffle) => vec![shuffle.region],
                MagicEventKind::RegionReordered(reorder) => vec![reorder.region],
                MagicEventKind::ObjectCreated { object, .. } => {
                    let region = object.location.region;
                    if owners.contains_key(&region) {
                        let size = sizes.entry(region).or_default();
                        *size = size
                            .checked_sub(1)
                            .ok_or(RecipientStreamError::UnsupportedDomain)?;
                    }
                    vec![region]
                }
                kind => zone_batch(kind).map_or_else(Vec::new, |zone| {
                    library_deltas(&owners, zone).into_keys().collect()
                }),
            };
            if let Some(zone) = zone_batch(&event.kind) {
                for (region, delta) in library_deltas(&owners, zone) {
                    let size = sizes.entry(region).or_default();
                    *size = size
                        .checked_add_signed(-delta)
                        .ok_or(RecipientStreamError::UnsupportedDomain)?;
                }
            }
            before[index].clone_from(&sizes);
            later.extend(
                regions
                    .into_iter()
                    .filter(|region| owners.contains_key(region)),
            );
        }
        let mut records = Vec::new();
        for (index, event) in batch.events.iter().enumerate() {
            self.redact_event(
                viewer,
                &event.kind,
                &before[index],
                &touched[index],
                &BTreeMap::new(),
                &mut records,
            )?;
        }
        Ok(KnowledgeBatch(records))
    }

    /// Capture a trusted next committed batch against this exact pre-batch
    /// engine. Disclosure and positions are evaluated just after each event,
    /// not from the final board. No journal or presentation projection is
    /// retained in the scratch replay; this is source work, not rollout work.
    /// The caller installs these records only with the containing `PlayerView`.
    ///
    /// # Errors
    /// Rejects nonparticipants, discontinuous/invalid native replay, bounds,
    /// unsupported topology or hidden zones the source adapters cannot place.
    /// The base engine is unchanged on success and failure. This is not an
    /// authentication boundary for external transcripts.
    pub fn capture_recipient_knowledge_batch(
        &self,
        viewer: PlayerId,
        batch: &CommittedBatch,
    ) -> Result<KnowledgeBatch, RecipientStreamError> {
        self.capture_knowledge_and_advance(viewer, batch)
            .map(|(_, records)| records)
    }

    pub(in crate::game) fn capture_knowledge_and_advance(
        &self,
        viewer: PlayerId,
        batch: &CommittedBatch,
    ) -> Result<(MagicEngine, KnowledgeBatch), RecipientStreamError> {
        if !self.active_game().players.contains_key(&viewer) {
            return Err(RecipientStreamError::InvalidRecipient);
        }
        let mut replay = super::recipient_committed_replay::CommittedReplay::new(self, batch)
            .map_err(|_| RecipientStreamError::UnsupportedDomain)?;
        let mut records = Vec::new();
        for event in &batch.events {
            let before = replay.engine().library_sizes();
            let departures = transfer_departures(replay.engine(), viewer, &event.kind);
            replay
                .advance(event)
                .map_err(|_| RecipientStreamError::UnsupportedDomain)?;
            replay.engine().redact_event(
                viewer,
                &event.kind,
                &before,
                &BTreeSet::new(),
                &departures,
                &mut records,
            )?;
            if records.len() > crate::recipient::history::MAX_HISTORY_RECORDS {
                return Err(RecipientStreamError::UnsupportedDomain);
            }
        }
        let next = replay
            .finish()
            .map_err(|_| RecipientStreamError::UnsupportedDomain)?;
        Ok((next, KnowledgeBatch(records)))
    }

    pub(in crate::game) fn redact_event(
        &self,
        viewer: PlayerId,
        kind: &MagicEventKind,
        before: &BTreeMap<RegionId, u32>,
        touched_later: &BTreeSet<RegionId>,
        departures: &BTreeMap<vizier_core::ObjectId, vizier_content_magic::CardDefId>,
        records: &mut Vec<KnowledgeRecord>,
    ) -> Result<(), RecipientStreamError> {
        use super::RecipientShuffleError;
        let owners = self.library_owners();
        match kind {
            MagicEventKind::ObjectCreated { object, .. } => {
                self.redact_created_knowledge(viewer, object, before, touched_later, records)?;
            }
            MagicEventKind::RegionShuffled(shuffle) if owners.contains_key(&shuffle.region) => {
                let observed = self.recipient_library_shuffle(viewer, shuffle).map_err(
                    |error| match error {
                        RecipientShuffleError::DifferentGame => RecipientStreamError::DifferentGame,
                        _ => RecipientStreamError::UnsupportedDomain,
                    },
                )?;
                records.push(KnowledgeRecord::Library {
                    owner: observed.owner,
                    change: KnowledgeChange::RandomizeOrder,
                });
            }
            MagicEventKind::RegionReordered(reorder) if owners.contains_key(&reorder.region) => {
                let observed = self
                    .recipient_library_reorder(viewer, reorder)
                    .map_err(library_error)?;
                records.push(KnowledgeRecord::Library {
                    owner: observed.owner,
                    change: KnowledgeChange::ForgetRange {
                        start: observed.start,
                        len: observed.len,
                        randomized: false,
                    },
                });
            }
            MagicEventKind::ObjectKnowledgeGranted {
                viewer: granted_to,
                grants,
                ..
            } => {
                for reveal in self
                    .recipient_library_reveals(viewer, *granted_to, grants)
                    .map_err(library_error)?
                {
                    let library = self.active_game().players[&reveal.owner].regions.library;
                    let change = match reveal.change {
                        KnowledgeChange::Position { definition, .. }
                            if touched_later.contains(&library) =>
                        {
                            KnowledgeChange::Membership {
                                definition,
                                minimum: 1,
                            }
                        }
                        change => change,
                    };
                    records.push(KnowledgeRecord::Library {
                        owner: reveal.owner,
                        change,
                    });
                }
                self.redact_hand_grants(viewer, *granted_to, grants, records)?;
            }
            kind => {
                let Some(zone) = zone_batch(kind) else {
                    return Ok(());
                };
                let position = if matches!(kind, MagicEventKind::CardsDrawn { .. }) {
                    LibraryWithdrawalPosition::DrawFromTop
                } else {
                    LibraryWithdrawalPosition::Concealed
                };
                self.redact_zone_batch(viewer, zone, before, position, departures, records)?;
            }
        }
        Ok(())
    }
}

impl MagicEngine {
    fn redact_hand_grants(
        &self,
        viewer: PlayerId,
        granted_to: PlayerId,
        grants: &[crate::state::ObjectKnowledgeGrant],
        records: &mut Vec<KnowledgeRecord>,
    ) -> Result<(), RecipientStreamError> {
        if granted_to != viewer {
            return Ok(());
        }
        let game = self.active_game();
        let known = crate::state::KnowledgeMask(
            crate::state::KnowledgeMask::EXISTENCE.0 | crate::state::KnowledgeMask::DEFINITION.0,
        );
        let mut disclosed = BTreeSet::new();
        for grant in grants.iter().filter(|grant| grant.facts.contains(known)) {
            let Some(object) = self.rules_query().object(grant.object) else {
                continue;
            };
            if let Some((owner, _)) = game
                .players
                .iter()
                .find(|(_, state)| state.regions.hand == object.location.region)
                && let Some(definition) = self.recipient_definition(viewer, grant.object)
            {
                if object.location.container.is_some() {
                    return Err(RecipientStreamError::UnsupportedDomain);
                }
                disclosed.insert((*owner, definition));
            }
        }
        for (owner, definition) in disclosed {
            let hand = game
                .regions
                .get(game.players[&owner].regions.hand)
                .ok_or(RecipientStreamError::UnsupportedDomain)?;
            let minimum = hand
                .loose_objects
                .iter()
                .filter(|object| self.recipient_definition(viewer, **object) == Some(definition))
                .count();
            records.push(KnowledgeRecord::Hand {
                owner,
                change: KnowledgeChange::Membership {
                    definition,
                    minimum: u32::try_from(minimum)
                        .map_err(|_| RecipientStreamError::UnsupportedDomain)?,
                },
                library: None,
            });
        }
        Ok(())
    }
}

impl MagicEngine {
    /// Emits each library withdrawal directly followed by its hand entry, then
    /// library insertions, then the remaining hand moves. Recipients pair an
    /// entry only with the withdrawal immediately before it.
    fn redact_zone_batch(
        &self,
        viewer: PlayerId,
        zone: &ZoneChangeBatch,
        before: &BTreeMap<RegionId, u32>,
        position: LibraryWithdrawalPosition,
        departures: &BTreeMap<vizier_core::ObjectId, vizier_content_magic::CardDefId>,
        records: &mut Vec<KnowledgeRecord>,
    ) -> Result<(), RecipientStreamError> {
        let library = self
            .library_moves_indexed(viewer, zone, before, position, departures)
            .map_err(library_error)?;
        let mut hands = self
            .hand_moves_indexed(viewer, zone, departures)
            .map_err(|error| match error {
                super::RecipientHandError::DifferentGame => RecipientStreamError::DifferentGame,
                super::RecipientHandError::InvalidRecipient => {
                    RecipientStreamError::InvalidRecipient
                }
            })?;
        let hand_record = |movement: super::ObservedHandMove| KnowledgeRecord::Hand {
            owner: movement.owner,
            change: movement.change,
            library: movement.library,
        };
        let mut insertions = Vec::new();
        let mut withdrawals = Vec::new();
        for (transition, movement) in library {
            let record = KnowledgeRecord::Library {
                owner: movement.owner,
                change: movement.change,
            };
            let Some(transition) = transition else {
                insertions.push(record);
                continue;
            };
            let entry = hands
                .iter()
                .position(|(index, hand)| {
                    *index == transition && matches!(hand.change, KnowledgeChange::Enter { .. })
                })
                .map(|entry| hands.remove(entry).1);
            withdrawals.push((movement, record, entry));
        }
        if matches!(position, LibraryWithdrawalPosition::Concealed) {
            // Keep each withdrawal adjacent to its hand entry for attribution,
            // but order these groups by disclosed facts, not private choices.
            withdrawals.sort_by_key(|(movement, _, entry)| {
                let KnowledgeChange::WithdrawUnpositioned { disclosed } = movement.change else {
                    unreachable!("concealed withdrawal");
                };
                (
                    movement.owner,
                    disclosed,
                    entry.map(|entry| {
                        let KnowledgeChange::Enter { disclosed } = entry.change else {
                            unreachable!("hand entry");
                        };
                        (entry.owner, disclosed, entry.library)
                    }),
                )
            });
        }
        for (_, record, entry) in withdrawals {
            records.push(record);
            if let Some(entry) = entry {
                records.push(hand_record(entry));
            }
        }
        records.extend(insertions);
        // Hands are unordered. Keep private transition/selection order out of
        // the remaining entries and departures as well as their cursor hash.
        hands.sort_by_key(|(_, movement)| match movement.change {
            KnowledgeChange::Enter { disclosed } => {
                (movement.owner, 1, disclosed, movement.library)
            }
            KnowledgeChange::Leave { disclosed } => (movement.owner, 0, disclosed, None),
            _ => unreachable!("hand movement"),
        });
        records.extend(hands.into_iter().map(|(_, movement)| hand_record(movement)));
        Ok(())
    }
}

fn library_error(error: super::RecipientLibraryError) -> RecipientStreamError {
    match error {
        super::RecipientLibraryError::InvalidRecipient => RecipientStreamError::InvalidRecipient,
        super::RecipientLibraryError::DifferentGame => RecipientStreamError::DifferentGame,
        super::RecipientLibraryError::UnsupportedDomain => RecipientStreamError::UnsupportedDomain,
    }
}

#[cfg(test)]
#[path = "recipient_knowledge_stream_tests.rs"]
mod tests;
