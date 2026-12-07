//! Bounded lower-bound membership and exact-position knowledge for one zone.
//! This is an information component, not a rules state or a hidden-state sampler.
use super::{CursorError, CursorUpdate, ObservationCursor, ObservationHeader};
use crate::SemanticLocation;
use std::collections::BTreeMap;
use vizier_core::CardDefId;
use vizier_core::{CanonicalEncode, CanonicalHasher};

#[path = "inventory.rs"]
mod inventory;
pub use inventory::{CardCountBounds, PartialZoneInventory};

pub const MAX_ZONE_KNOWLEDGE_CARDS: u32 = 1024;
/// Unattributed undisclosed withdrawals retained for one zone.
pub const MAX_ZONE_WITHDRAWALS: u32 = 65_536;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneKnowledgeRecord {
    pub location: SemanticLocation,
    pub count: u32,
    /// Remembered multiplicity before unattributed withdrawals. Current
    /// counts must satisfy the shared missing-copy budget below.
    pub minimum: BTreeMap<CardDefId, u32>,
    /// Zero-based positions in the selected zone's declared order convention.
    pub positions: BTreeMap<u32, CardDefId>,
    /// Undisclosed withdrawals not yet attributed. Each removed at most one
    /// remembered member, so the zone holds every remembered member except at
    /// most this many. It is never capped: merging withdrawals would let an
    /// attribution consume another withdrawal's allowance.
    pub withdrawn: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneKnowledge(ZoneKnowledgeRecord);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnowledgeError {
    ScopeMismatch,
    Capacity,
    InvalidMultiplicity,
    InvalidPosition,
    Contradiction,
}

/// These updates require permitted source evidence and a bound zone scope.
/// Their canonical encoding alone does not authorize an observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnowledgeChange {
    Membership {
        definition: CardDefId,
        minimum: u32,
    },
    Position {
        position: u32,
        definition: CardDefId,
    },
    RandomizeOrder,
    ConcealedChosenOrder,
    /// A card left from a position. `disclosed` names it when the recipient
    /// saw it; a known position names it too. Otherwise it may have been any
    /// remembered member, so one more member may be missing.
    Withdraw {
        position: u32,
        disclosed: Option<CardDefId>,
    },
    /// A card entered at a position, shifting later positions. A disclosed
    /// card is remembered at that position.
    Insert {
        position: u32,
        disclosed: Option<CardDefId>,
    },
    /// Forgets positions in `start..start + len` without changing membership,
    /// for a random or concealed chosen reorder of part of the zone.
    ForgetRange {
        start: u32,
        len: u32,
        randomized: bool,
    },
    /// One earlier undisclosed withdrawal is now known to have been this card.
    AttributeWithdrawn {
        definition: CardDefId,
    },
    /// A card entered an unordered zone such as a hand.
    Enter {
        disclosed: Option<CardDefId>,
    },
    /// A card left an unordered zone such as a hand.
    Leave {
        disclosed: Option<CardDefId>,
    },
    /// A card left, but its position was not recipient-observable. Previously
    /// known positions cannot identify a concealed selection or stay aligned.
    WithdrawUnpositioned {
        disclosed: Option<CardDefId>,
    },
    /// A card entered without an observable insertion position. Keep permitted
    /// membership, not the engine's private insertion index or chosen order.
    InsertUnpositioned {
        disclosed: Option<CardDefId>,
    },
    /// Adds the disclosed inventory of an already inserted blind group.
    /// Does not link its definitions to the group's concealed chosen order.
    InsertedMembers {
        definition: CardDefId,
        count: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneKnowledgeObservation {
    pub location: SemanticLocation,
    pub change: KnowledgeChange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnowledgeRecordError {
    Cursor(CursorError),
    Knowledge(KnowledgeError),
}

impl CanonicalEncode for ZoneKnowledgeObservation {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.bytes(b"vizier-zone-knowledge-observation-v1");
        hash.u64(self.location.region.0);
        hash.bool(self.location.container.is_some());
        if let Some(container) = self.location.container {
            hash.u64(container.0);
        }
        hash.value(&self.change);
    }
}

impl ZoneKnowledge {
    /// Starts with a public count and no optional remembered card identities.
    /// # Errors
    /// Rejects counts above this component's admission bound; never truncates.
    pub fn new(location: SemanticLocation, count: u32) -> Result<Self, KnowledgeError> {
        Self::restore(ZoneKnowledgeRecord {
            location,
            count,
            minimum: BTreeMap::new(),
            positions: BTreeMap::new(),
            withdrawn: 0,
        })
    }

    /// Validates consistency and bounds, not source permission or content IDs.
    /// The enclosing engine must validate definitions against its pinned pack.
    /// # Errors
    /// Rejects impossible multiplicities/positions and over-budget records.
    pub fn restore(record: ZoneKnowledgeRecord) -> Result<Self, KnowledgeError> {
        // Withdrawn members may leave more remembered definitions than cards;
        // the member total below still has to fit.
        if record.count > MAX_ZONE_KNOWLEDGE_CARDS
            || record.minimum.len() > MAX_ZONE_KNOWLEDGE_CARDS as usize
            || record.positions.len() > record.count as usize
        {
            return Err(KnowledgeError::Capacity);
        }
        let mut total = 0_u32;
        for count in record.minimum.values() {
            if *count == 0 {
                return Err(KnowledgeError::InvalidMultiplicity);
            }
            total = total
                .checked_add(*count)
                .ok_or(KnowledgeError::Contradiction)?;
        }
        if record.withdrawn > MAX_ZONE_WITHDRAWALS {
            return Err(KnowledgeError::Capacity);
        }
        // Remembered members that must still be present have to fit.
        if total.saturating_sub(record.withdrawn) > record.count {
            return Err(KnowledgeError::Contradiction);
        }
        let mut positioned = BTreeMap::<CardDefId, u32>::new();
        for (position, definition) in &record.positions {
            if *position >= record.count {
                return Err(KnowledgeError::InvalidPosition);
            }
            let count = positioned.entry(*definition).or_default();
            *count += 1;
            if *count > record.minimum.get(definition).copied().unwrap_or(0) {
                return Err(KnowledgeError::Contradiction);
            }
        }
        Ok(Self(record))
    }

    #[must_use]
    pub const fn record(&self) -> &ZoneKnowledgeRecord {
        &self.0
    }

    /// The remembered card at a position, which a withdrawal from there
    /// discloses even when the source did not.
    #[must_use]
    pub fn known_at(&self, position: u32) -> Option<CardDefId> {
        self.0.positions.get(&position).copied()
    }

    /// Checks an independently proposed ordered zone against this component.
    /// This does not validate content, cross-zone constraints or probability.
    /// It never reads authoritative hidden state or changes remembered facts.
    #[must_use]
    pub fn permits_order(&self, candidate: &[CardDefId]) -> bool {
        if candidate.len() != self.0.count as usize
            || self
                .0
                .positions
                .iter()
                .any(|(position, definition)| candidate[*position as usize] != *definition)
        {
            return false;
        }
        let mut missing: u32 = self.0.minimum.values().sum();
        if missing <= self.0.withdrawn {
            return true;
        }
        // Allocate only for remembered definitions, never all unknown candidates.
        let mut remaining = self.0.minimum.clone();
        for definition in candidate {
            if let Some(count) = remaining.get_mut(definition)
                && *count > 0
            {
                *count -= 1;
                missing -= 1;
                if missing <= self.0.withdrawn {
                    return true;
                }
            }
        }
        false
    }

    /// Applies an already permitted knowledge fact. A rejected change leaves
    /// the component unchanged. Batch/cursor atomicity belongs to its caller.
    /// # Errors
    /// Rejects contradictory or out-of-range facts, without guessing hidden data.
    pub fn apply(&mut self, change: KnowledgeChange) -> Result<(), KnowledgeError> {
        match change {
            KnowledgeChange::Membership {
                definition,
                minimum,
            } => self.membership(definition, minimum),
            KnowledgeChange::Position {
                position,
                definition,
            } => {
                if position >= self.0.count {
                    return Err(KnowledgeError::InvalidPosition);
                }
                if let Some(previous) = self.0.positions.get(&position) {
                    return if *previous == definition {
                        Ok(())
                    } else {
                        Err(KnowledgeError::Contradiction)
                    };
                }
                let minimum = self
                    .0
                    .positions
                    .values()
                    .filter(|value| **value == definition)
                    .count();
                let minimum = u32::try_from(minimum).map_err(|_| KnowledgeError::Capacity)? + 1;
                self.membership(definition, minimum)?;
                self.0.positions.insert(position, definition);
                Ok(())
            }
            KnowledgeChange::RandomizeOrder | KnowledgeChange::ConcealedChosenOrder => {
                // Same exact constraints, different sampling priors in the log.
                self.0.positions.clear();
                Ok(())
            }
            KnowledgeChange::Withdraw { .. }
            | KnowledgeChange::Insert { .. }
            | KnowledgeChange::ForgetRange { .. }
            | KnowledgeChange::AttributeWithdrawn { .. }
            | KnowledgeChange::Enter { .. }
            | KnowledgeChange::Leave { .. }
            | KnowledgeChange::WithdrawUnpositioned { .. }
            | KnowledgeChange::InsertUnpositioned { .. }
            | KnowledgeChange::InsertedMembers { .. } => {
                let mut next = self.0.clone();
                movement(&mut next, change)?;
                *self = Self::restore(next)?;
                Ok(())
            }
        }
    }

    /// Applies one scoped record together with its cursor. Returns false for an
    /// exact duplicate. Source permission and content validation remain required.
    /// # Errors
    /// Rejects wrong zones, invalid records or contradictory facts atomically.
    pub fn apply_record(
        &mut self,
        cursor: &mut ObservationCursor,
        header: ObservationHeader,
        observation: ZoneKnowledgeObservation,
    ) -> Result<bool, KnowledgeRecordError> {
        if observation.location != self.0.location {
            return Err(KnowledgeRecordError::Knowledge(
                KnowledgeError::ScopeMismatch,
            ));
        }
        let update = cursor
            .check_payload(header, &observation)
            .map_err(KnowledgeRecordError::Cursor)?;
        let CursorUpdate::Next(next) = update else {
            return Ok(false);
        };
        self.apply(observation.change)
            .map_err(KnowledgeRecordError::Knowledge)?;
        *cursor = next;
        Ok(true)
    }

    fn membership(&mut self, definition: CardDefId, minimum: u32) -> Result<(), KnowledgeError> {
        if minimum == 0 {
            return Err(KnowledgeError::InvalidMultiplicity);
        }
        let previous = self.0.minimum.get(&definition).copied().unwrap_or(0);
        if minimum <= previous {
            return Ok(());
        }
        let total: u32 = self.0.minimum.values().sum();
        // Remembered members that may have been withdrawn need not fit.
        if minimum > self.0.count
            || (total - previous + minimum).saturating_sub(self.0.withdrawn) > self.0.count
        {
            return Err(KnowledgeError::Contradiction);
        }
        self.0.minimum.insert(definition, minimum);
        Ok(())
    }
}

/// Applies a movement change to a record copy; the caller revalidates it.
fn movement(
    record: &mut ZoneKnowledgeRecord,
    change: KnowledgeChange,
) -> Result<(), KnowledgeError> {
    match change {
        KnowledgeChange::InsertedMembers { definition, count } => {
            if count == 0 || count > MAX_ZONE_KNOWLEDGE_CARDS {
                return Err(KnowledgeError::InvalidMultiplicity);
            }
            let previous = record.minimum.get(&definition).copied().unwrap_or(0);
            let minimum = previous
                .checked_add(count)
                .ok_or(KnowledgeError::InvalidMultiplicity)?;
            record.minimum.insert(definition, minimum);
        }
        KnowledgeChange::WithdrawUnpositioned { disclosed } => {
            record.count = record
                .count
                .checked_sub(1)
                .ok_or(KnowledgeError::InvalidPosition)?;
            record.positions.clear();
            match disclosed {
                Some(definition) => forget_member(record, definition),
                None => record.withdrawn += 1,
            }
        }
        KnowledgeChange::InsertUnpositioned { disclosed } => {
            if record.count >= MAX_ZONE_KNOWLEDGE_CARDS {
                return Err(KnowledgeError::Capacity);
            }
            record.positions.clear();
            record.count += 1;
            if let Some(definition) = disclosed {
                *record.minimum.entry(definition).or_default() += 1;
            }
        }
        KnowledgeChange::Withdraw {
            position,
            disclosed,
        } => {
            if position >= record.count {
                return Err(KnowledgeError::InvalidPosition);
            }
            let known = record.positions.remove(&position);
            let identity = match (known, disclosed) {
                (Some(known), Some(disclosed)) if known != disclosed => {
                    return Err(KnowledgeError::Contradiction);
                }
                (known, disclosed) => known.or(disclosed),
            };
            record.positions = shift(&record.positions, position, -1);
            record.count -= 1;
            match identity {
                Some(definition) => forget_member(record, definition),
                None => record.withdrawn += 1,
            }
        }
        KnowledgeChange::Insert {
            position,
            disclosed,
        } => {
            if position > record.count {
                return Err(KnowledgeError::InvalidPosition);
            }
            if record.count >= MAX_ZONE_KNOWLEDGE_CARDS {
                return Err(KnowledgeError::Capacity);
            }
            record.positions = shift(&record.positions, position, 1);
            record.count += 1;
            if let Some(definition) = disclosed {
                *record.minimum.entry(definition).or_default() += 1;
                record.positions.insert(position, definition);
            }
        }
        KnowledgeChange::ForgetRange { start, len, .. } => {
            let end = start
                .checked_add(len)
                .filter(|end| *end <= record.count)
                .ok_or(KnowledgeError::InvalidPosition)?;
            record
                .positions
                .retain(|position, _| !(start..end).contains(position));
        }
        KnowledgeChange::AttributeWithdrawn { definition } => {
            if record.withdrawn == 0 {
                return Err(KnowledgeError::Contradiction);
            }
            record.withdrawn -= 1;
            forget_member(record, definition);
        }
        KnowledgeChange::Enter { disclosed } => {
            if !record.positions.is_empty() {
                return Err(KnowledgeError::InvalidPosition);
            }
            if record.count >= MAX_ZONE_KNOWLEDGE_CARDS {
                return Err(KnowledgeError::Capacity);
            }
            record.count += 1;
            if let Some(definition) = disclosed {
                *record.minimum.entry(definition).or_default() += 1;
            }
        }
        KnowledgeChange::Leave { disclosed } => {
            if !record.positions.is_empty() {
                return Err(KnowledgeError::InvalidPosition);
            }
            record.count = record
                .count
                .checked_sub(1)
                .ok_or(KnowledgeError::InvalidPosition)?;
            match disclosed {
                Some(definition) => forget_member(record, definition),
                None => record.withdrawn += 1,
            }
        }
        KnowledgeChange::Membership { .. }
        | KnowledgeChange::Position { .. }
        | KnowledgeChange::RandomizeOrder
        | KnowledgeChange::ConcealedChosenOrder => unreachable!("not a movement change"),
    }
    Ok(())
}

/// One card of this definition left. Positioned copies are still present, so
/// only an unpositioned remembered copy can be the one that left.
fn forget_member(record: &mut ZoneKnowledgeRecord, definition: CardDefId) {
    let positioned = record
        .positions
        .values()
        .filter(|value| **value == definition)
        .count();
    if let Some(count) = record.minimum.get_mut(&definition)
        && *count as usize > positioned
    {
        *count -= 1;
        if *count == 0 {
            record.minimum.remove(&definition);
        }
    }
}

fn shift(positions: &BTreeMap<u32, CardDefId>, from: u32, delta: i8) -> BTreeMap<u32, CardDefId> {
    positions
        .iter()
        .map(|(position, definition)| {
            let moved = match (delta, *position >= from) {
                (1, true) => position + 1,
                (-1, true) => position - 1,
                _ => *position,
            };
            (moved, *definition)
        })
        .collect()
}

impl CanonicalEncode for KnowledgeChange {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.bytes(b"vizier-zone-knowledge-change-v1");
        match self {
            Self::Membership {
                definition,
                minimum,
            } => {
                hash.tag(0);
                hash.value(definition);
                hash.u32(*minimum);
            }
            Self::Position {
                position,
                definition,
            } => {
                hash.tag(1);
                hash.u32(*position);
                hash.value(definition);
            }
            Self::RandomizeOrder => hash.tag(2),
            Self::ConcealedChosenOrder => hash.tag(3),
            Self::Withdraw {
                position,
                disclosed,
            } => {
                hash.tag(4);
                hash.u32(*position);
                hash.bool(disclosed.is_some());
                if let Some(definition) = disclosed {
                    hash.value(definition);
                }
            }
            Self::Insert {
                position,
                disclosed,
            } => {
                hash.tag(5);
                hash.u32(*position);
                hash.bool(disclosed.is_some());
                if let Some(definition) = disclosed {
                    hash.value(definition);
                }
            }
            Self::ForgetRange {
                start,
                len,
                randomized,
            } => {
                hash.tag(6);
                hash.u32(*start);
                hash.u32(*len);
                hash.bool(*randomized);
            }
            Self::AttributeWithdrawn { definition } => {
                hash.tag(7);
                hash.value(definition);
            }
            Self::Enter { disclosed } | Self::Leave { disclosed } => {
                hash.tag(if matches!(self, Self::Enter { .. }) {
                    8
                } else {
                    9
                });
                hash.bool(disclosed.is_some());
                if let Some(definition) = disclosed {
                    hash.value(definition);
                }
            }
            Self::WithdrawUnpositioned { disclosed } | Self::InsertUnpositioned { disclosed } => {
                hash.tag(if matches!(self, Self::WithdrawUnpositioned { .. }) {
                    10
                } else {
                    11
                });
                hash.bool(disclosed.is_some());
                if let Some(definition) = disclosed {
                    hash.value(definition);
                }
            }
            Self::InsertedMembers { definition, count } => {
                hash.tag(12);
                hash.value(definition);
                hash.u32(*count);
            }
        }
    }
}

/// Where an unordered zone's undisclosed cards came from: a library location,
/// or `None` for a card whose origin this recipient never observed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HiddenLineage(BTreeMap<Option<SemanticLocation>, u32>);

impl HiddenLineage {
    /// Starts with `unknown` undisclosed cards of unobserved origin.
    #[must_use]
    pub fn new(unknown: u32) -> Self {
        let mut origins = BTreeMap::new();
        if unknown > 0 {
            origins.insert(None, unknown);
        }
        Self(origins)
    }

    /// Restores recorded origins. Counts may exceed the zone's undisclosed
    /// cards, since several origins keep upper bounds.
    /// # Errors
    /// Rejects zero counts and totals above the withdrawal bound.
    pub fn restore(
        origins: BTreeMap<Option<SemanticLocation>, u32>,
    ) -> Result<Self, KnowledgeError> {
        let mut total = 0_u32;
        for count in origins.values() {
            if *count == 0 {
                return Err(KnowledgeError::InvalidMultiplicity);
            }
            total = total.checked_add(*count).ok_or(KnowledgeError::Capacity)?;
        }
        if total > MAX_ZONE_WITHDRAWALS {
            return Err(KnowledgeError::Capacity);
        }
        Ok(Self(origins))
    }

    /// Undisclosed cards by origin.
    #[must_use]
    pub const fn origins(&self) -> &BTreeMap<Option<SemanticLocation>, u32> {
        &self.0
    }

    /// Records an undisclosed card entering from `origin`.
    pub fn enter(&mut self, origin: Option<SemanticLocation>) {
        *self.0.entry(origin).or_default() += 1;
    }

    /// Records a card leaving the zone. `hidden_member` is true when the zone's
    /// knowledge proves the leaving card was one of its undisclosed cards. If
    /// every undisclosed card came from one library, that library's withdrawal
    /// is attributed; otherwise nothing is.
    pub fn leave(&mut self, hidden_member: bool) -> Option<SemanticLocation> {
        let single = match self.0.keys().collect::<Vec<_>>().as_slice() {
            [origin] => Some(**origin),
            _ => None,
        };
        // With one origin it does not matter which undisclosed card left.
        // With several, the counts stay as an upper bound; attribution then
        // needs every remaining undisclosed card to share one origin anyway.
        if hidden_member
            && let Some(origin) = single
            && let Some(count) = self.0.get_mut(&origin)
        {
            *count -= 1;
            if *count == 0 {
                self.0.remove(&origin);
            }
        }
        single.flatten().filter(|_| hidden_member)
    }
}

/// A library that must receive `AttributeWithdrawn` for a revealed card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WithdrawalAttribution {
    pub library: SemanticLocation,
    pub definition: CardDefId,
}

/// Applies an `Enter` or `Leave` to an unordered zone and its lineage. An
/// undisclosed card entering records `origin`. A disclosed card leaving is
/// provably one of the undisclosed cards when the zone remembers no copy of
/// it; if every undisclosed card came from one library, that library's
/// withdrawal is attributed. A rejected change leaves both unchanged.
/// # Errors
/// Rejects changes other than `Enter` and `Leave`, and invalid movements.
pub fn apply_unordered(
    zone: &mut ZoneKnowledge,
    lineage: &mut HiddenLineage,
    change: KnowledgeChange,
    origin: Option<SemanticLocation>,
) -> Result<Option<WithdrawalAttribution>, KnowledgeError> {
    match change {
        KnowledgeChange::Enter { disclosed } => {
            zone.apply(change)?;
            if disclosed.is_none() {
                lineage.enter(origin);
            }
            Ok(None)
        }
        KnowledgeChange::Leave { disclosed } => {
            let hidden_member = disclosed.is_some_and(|definition| {
                !zone.0.minimum.contains_key(&definition)
                    && zone.0.minimum.values().sum::<u32>() < zone.0.count
            });
            zone.apply(change)?;
            Ok(lineage
                .leave(hidden_member)
                .zip(disclosed)
                .map(|(library, definition)| WithdrawalAttribution {
                    library,
                    definition,
                }))
        }
        _ => Err(KnowledgeError::InvalidPosition),
    }
}

#[cfg(test)]
#[path = "knowledge_tests.rs"]
mod tests;
