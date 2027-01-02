//! One committed batch of knowledge records, applied atomically with the stream
//! cursor. This accumulates library and hand knowledge; it is not the rules state.
use std::collections::BTreeMap;

use super::knowledge::{
    HiddenLineage, KnowledgeChange, KnowledgeError, ZoneKnowledge, ZoneKnowledgeRecord,
    apply_unordered,
};
use super::{CursorError, CursorUpdate, ObservationCursor, ObservationHeader};
use crate::SemanticLocation;
use vizier_core::CardDefId;
use vizier_core::{CanonicalEncode, CanonicalHasher, PlayerId};

/// One knowledge change for a player's library or hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnowledgeRecord {
    Library {
        owner: PlayerId,
        change: KnowledgeChange,
    },
    /// `library` names the library an entering card came from. It pairs with
    /// the withdrawal directly before it.
    Hand {
        owner: PlayerId,
        change: KnowledgeChange,
        library: Option<PlayerId>,
    },
}

/// A committed batch's records in event order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnowledgeBatch(pub Vec<KnowledgeRecord>);

impl CanonicalEncode for KnowledgeBatch {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.bytes(b"vizier-knowledge-batch-v1");
        hash.u64(self.0.len() as u64);
        for record in &self.0 {
            match record {
                KnowledgeRecord::Library { owner, change } => {
                    hash.tag(0);
                    hash.value(owner);
                    hash.value(change);
                }
                KnowledgeRecord::Hand {
                    owner,
                    change,
                    library,
                } => {
                    hash.tag(1);
                    hash.value(owner);
                    hash.value(change);
                    hash.bool(library.is_some());
                    if let Some(library) = library {
                        hash.value(library);
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchError {
    Cursor(CursorError),
    Knowledge(KnowledgeError),
    UnknownPlayer,
}

/// How much remembered observation the knowledge holds beyond current rights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryCompleteness {
    /// Current rights only, as a fresh export mid-game produces.
    Absent,
    /// Every batch after this stream sequence, without a gap.
    AccumulatedFrom(u64),
    /// Every observation since the game started.
    Complete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Hand {
    zone: ZoneKnowledge,
    lineage: HiddenLineage,
}

/// Library and hand knowledge for every player, advanced one committed batch
/// at a time. A rejected batch changes neither the knowledge nor the cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipientKnowledge {
    cursor: ObservationCursor,
    memory: MemoryCompleteness,
    libraries: BTreeMap<PlayerId, ZoneKnowledge>,
    hands: BTreeMap<PlayerId, Hand>,
}

impl RecipientKnowledge {
    /// Starts from public counts: `(library, library count, hand, hand count)`
    /// for each player. Hand cards of unobserved origin block attribution.
    /// # Errors
    /// Rejects counts above the zone bound.
    pub fn fresh(
        cursor: ObservationCursor,
        players: &[(PlayerId, SemanticLocation, u32, SemanticLocation, u32)],
    ) -> Result<Self, KnowledgeError> {
        let mut zones = Vec::new();
        for (player, library, library_count, hand, hand_count) in players {
            zones.push((
                *player,
                ZoneKnowledge::new(*library, *library_count)?,
                ZoneKnowledge::new(*hand, *hand_count)?,
            ));
        }
        Ok(Self::from_zones(cursor, MemoryCompleteness::Absent, zones))
    }

    /// Starts from exported `(player, library, hand)` knowledge. A hand's
    /// unremembered cards are of unobserved origin and block attribution.
    #[must_use]
    pub fn from_zones(
        cursor: ObservationCursor,
        memory: MemoryCompleteness,
        zones: impl IntoIterator<Item = (PlayerId, ZoneKnowledge, ZoneKnowledge)>,
    ) -> Self {
        let mut libraries = BTreeMap::new();
        let mut hands = BTreeMap::new();
        for (player, library, hand) in zones {
            let remembered = hand.record().minimum.values().sum::<u32>();
            let lineage = HiddenLineage::new(hand.record().count.saturating_sub(remembered));
            libraries.insert(player, library);
            hands.insert(
                player,
                Hand {
                    zone: hand,
                    lineage,
                },
            );
        }
        Self {
            cursor,
            memory,
            libraries,
            hands,
        }
    }

    /// Restores `(player, library, hand, hand lineage)` knowledge, as a
    /// checkpoint records it.
    /// # Errors
    /// Rejects duplicate players and lineage naming a location that is not a
    /// player's library.
    pub fn restore(
        cursor: ObservationCursor,
        memory: MemoryCompleteness,
        zones: Vec<(PlayerId, ZoneKnowledge, ZoneKnowledge, HiddenLineage)>,
    ) -> Result<Self, KnowledgeError> {
        if matches!(memory, MemoryCompleteness::AccumulatedFrom(from) if from > cursor.record().head.sequence)
        {
            return Err(KnowledgeError::Contradiction);
        }
        let libraries = zones
            .iter()
            .map(|(_, library, _, _)| library.record().location)
            .collect::<Vec<_>>();
        let mut restored = Self {
            cursor,
            memory,
            libraries: BTreeMap::new(),
            hands: BTreeMap::new(),
        };
        for (player, library, hand, lineage) in zones {
            if lineage
                .origins()
                .keys()
                .flatten()
                .any(|origin| !libraries.contains(origin))
            {
                return Err(KnowledgeError::ScopeMismatch);
            }
            if restored.libraries.insert(player, library).is_some() {
                return Err(KnowledgeError::Contradiction);
            }
            restored.hands.insert(
                player,
                Hand {
                    zone: hand,
                    lineage,
                },
            );
        }
        Ok(restored)
    }

    /// Every player's library, hand and hand lineage, in player order.
    pub fn zones(
        &self,
    ) -> impl Iterator<Item = (PlayerId, &ZoneKnowledge, &ZoneKnowledge, &HiddenLineage)> {
        self.libraries.iter().filter_map(|(player, library)| {
            let hand = self.hands.get(player)?;
            Some((*player, library, &hand.zone, &hand.lineage))
        })
    }

    #[must_use]
    pub const fn cursor(&self) -> &ObservationCursor {
        &self.cursor
    }

    #[must_use]
    pub const fn memory(&self) -> MemoryCompleteness {
        self.memory
    }

    #[must_use]
    pub fn library(&self, player: PlayerId) -> Option<&ZoneKnowledge> {
        self.libraries.get(&player)
    }

    #[must_use]
    pub fn hand(&self, player: PlayerId) -> Option<&ZoneKnowledge> {
        self.hands.get(&player).map(|hand| &hand.zone)
    }

    /// Checks current permitted observations against retained memory. This
    /// validates scope, counts and evidence, not authority to supply memory.
    /// A trusted source must separately certify the observation stream.
    #[must_use]
    pub fn covers(&self, current: &Self) -> bool {
        self.cursor.record().scope == current.cursor.record().scope
            && self.libraries.keys().eq(current.libraries.keys())
            && current.zones().all(|(player, library, hand, _)| {
                let covers = |remembered: &ZoneKnowledge, observed: &ZoneKnowledge| {
                    let (remembered, observed) = (remembered.record(), observed.record());
                    remembered.location == observed.location
                        && remembered.count == observed.count
                        && observed.minimum.iter().all(|(definition, count)| {
                            remembered.minimum.get(definition).copied().unwrap_or(0) >= *count
                        })
                        && observed.positions.iter().all(|(position, definition)| {
                            remembered.positions.get(position) == Some(definition)
                        })
                };
                covers(&self.libraries[&player], library) && covers(&self.hands[&player].zone, hand)
            })
    }

    /// The records that add to this memory what `current` still shows and it
    /// lost: a move whose place nobody saw drops every known position, also
    /// that of a card the recipient may still look at. Known positions come
    /// first, because each of them already counts as a member.
    #[must_use]
    pub fn still_shown(&self, current: &Self) -> Vec<KnowledgeRecord> {
        let mut records = Vec::new();
        for (owner, library, hand, _) in current.zones() {
            let (Some(kept), Some(kept_hand)) =
                (self.libraries.get(&owner), self.hands.get(&owner))
            else {
                continue;
            };
            let (shown, kept) = (library.record(), kept.record());
            let library = |change| KnowledgeRecord::Library { owner, change };
            records.extend(
                shown
                    .positions
                    .iter()
                    .filter(|(position, _)| !kept.positions.contains_key(position))
                    .map(|(&position, &definition)| {
                        library(KnowledgeChange::Position {
                            position,
                            definition,
                        })
                    }),
            );
            records.extend(missing_members(kept, shown).map(library));
            records.extend(
                missing_members(kept_hand.zone.record(), hand.record()).map(|change| {
                    KnowledgeRecord::Hand {
                        owner,
                        change,
                        library: None,
                    }
                }),
            );
        }
        records
    }

    /// Applies one batch after checking it against the cursor. Returns false for
    /// an exact duplicate. A hand entry pairs only with the library withdrawal
    /// directly before it: a drawn card whose position was known enters
    /// disclosed. A revealed undisclosed hand card from one library attributes
    /// that library's withdrawal.
    /// # Errors
    /// Rejects stream errors, unknown players and contradictory records, leaving
    /// the knowledge and cursor unchanged.
    pub fn apply_batch(
        &mut self,
        header: ObservationHeader,
        batch: &KnowledgeBatch,
    ) -> Result<bool, BatchError> {
        let update = self
            .cursor
            .check_payload(header, batch)
            .map_err(BatchError::Cursor)?;
        let CursorUpdate::Next(cursor) = update else {
            return Ok(false);
        };
        let mut next = self.clone();
        next.apply_changes(&batch.0)?;
        // Memory accumulates from the first applied batch; a gap never
        // reaches here, so a marker is only ever raised by a contiguous stream.
        if next.memory == MemoryCompleteness::Absent {
            next.memory = MemoryCompleteness::AccumulatedFrom(self.cursor.record().head.sequence);
        }
        next.cursor = cursor;
        *self = next;
        Ok(true)
    }

    /// Applies already scoped event records to a private capture scratch fold.
    /// The caller owns rollback and commits the final batch/cursor atomically.
    ///
    /// # Errors
    ///
    /// Returns the first record that the fold cannot apply; the fold is then
    /// partially updated and the caller discards it.
    pub fn apply_changes(&mut self, records: &[KnowledgeRecord]) -> Result<(), BatchError> {
        // The withdrawal directly before a hand entry is that entry's source.
        let mut previous: Option<(PlayerId, Option<CardDefId>)> = None;
        for record in records {
            let withdrawal = previous.take();
            match *record {
                KnowledgeRecord::Library { owner, change } => {
                    let library = self
                        .libraries
                        .get_mut(&owner)
                        .ok_or(BatchError::UnknownPlayer)?;
                    if let KnowledgeChange::Withdraw {
                        position,
                        disclosed,
                    } = change
                    {
                        previous = Some((owner, disclosed.or_else(|| library.known_at(position))));
                    } else if let KnowledgeChange::WithdrawUnpositioned { disclosed } = change {
                        previous = Some((owner, disclosed));
                    }
                    library.apply(change).map_err(BatchError::Knowledge)?;
                }
                KnowledgeRecord::Hand {
                    owner,
                    change,
                    library,
                } => self.apply_hand(owner, change, library, withdrawal)?,
            }
        }
        Ok(())
    }

    fn apply_hand(
        &mut self,
        owner: PlayerId,
        mut change: KnowledgeChange,
        library: Option<PlayerId>,
        withdrawal: Option<(PlayerId, Option<CardDefId>)>,
    ) -> Result<(), BatchError> {
        let mut origin = None;
        if let (KnowledgeChange::Enter { disclosed: None }, Some(source)) = (change, library) {
            match withdrawal
                .filter(|(from, _)| *from == source)
                .and_then(|(_, known)| known)
            {
                Some(known) => {
                    change = KnowledgeChange::Enter {
                        disclosed: Some(known),
                    }
                }
                None => {
                    origin = Some(
                        self.libraries
                            .get(&source)
                            .ok_or(BatchError::UnknownPlayer)?
                            .record()
                            .location,
                    );
                }
            }
        }
        let hand = self
            .hands
            .get_mut(&owner)
            .ok_or(BatchError::UnknownPlayer)?;
        if matches!(change, KnowledgeChange::Membership { .. }) {
            // A reveal does not move the card. Origins remain conservative
            // upper bounds; do not invent an origin for the revealed copy.
            return hand.zone.apply(change).map_err(BatchError::Knowledge);
        }
        let attribution = apply_unordered(&mut hand.zone, &mut hand.lineage, change, origin)
            .map_err(BatchError::Knowledge)?;
        if let Some(attribution) = attribution
            && let Some(library) = self
                .libraries
                .values_mut()
                .find(|library| library.record().location == attribution.library)
            && library.record().withdrawn > 0
        {
            library
                .apply(KnowledgeChange::AttributeWithdrawn {
                    definition: attribution.definition,
                })
                .map_err(BatchError::Knowledge)?;
        }
        Ok(())
    }
}

fn missing_members<'a>(
    kept: &'a ZoneKnowledgeRecord,
    shown: &'a ZoneKnowledgeRecord,
) -> impl Iterator<Item = KnowledgeChange> + 'a {
    shown
        .minimum
        .iter()
        .filter(|(definition, count)| kept.minimum.get(definition).copied().unwrap_or(0) < **count)
        .map(|(&definition, &minimum)| KnowledgeChange::Membership {
            definition,
            minimum,
        })
}

#[cfg(test)]
#[path = "knowledge_batch_tests.rs"]
mod tests;
