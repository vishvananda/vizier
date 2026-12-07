//! Current inventory constraints, without assigning definitions to opaque slots.
use super::{KnowledgeError, MAX_ZONE_KNOWLEDGE_CARDS, ZoneKnowledge};
use std::collections::BTreeMap;
use vizier_core::CardDefId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardCountBounds {
    pub minimum: u32,
    pub maximum: u32,
}

impl CardCountBounds {
    #[must_use]
    pub const fn exact(self) -> Option<u32> {
        if self.minimum == self.maximum {
            Some(self.minimum)
        } else {
            None
        }
    }
}

/// A cardinality, current per-definition floors and a shared missing-copy
/// constraint. Unpositioned membership does not bind a physical card or order.
/// This input has no deck prior, RNG, witness definitions or native identities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartialZoneInventory {
    count: u32,
    positions: BTreeMap<u32, CardDefId>,
    floors: BTreeMap<CardDefId, u32>,
    residual: BTreeMap<CardDefId, u32>,
    withdrawn: u32,
}

impl ZoneKnowledge {
    /// Combine remembered observations with recipient-permitted current facts.
    /// `members` includes any positioned copies it describes: overlapping facts
    /// about the same definition are lower bounds, not distinct inventory.
    /// Permission and pinned content validation belong to the containing view.
    ///
    /// # Errors
    /// Rejects conflicting positions, impossible combined floors and capacity
    /// overflow. Neither argument nor the remembered record changes on failure.
    pub fn partial_inventory(
        &self,
        members: &BTreeMap<CardDefId, u32>,
        positions: &BTreeMap<u32, CardDefId>,
    ) -> Result<PartialZoneInventory, KnowledgeError> {
        let record = self.record();
        if members.len() > MAX_ZONE_KNOWLEDGE_CARDS as usize
            || positions.len() > record.count as usize
        {
            return Err(KnowledgeError::Capacity);
        }
        let mut positioned = record.positions.clone();
        for (position, definition) in positions {
            if *position >= record.count {
                return Err(KnowledgeError::InvalidPosition);
            }
            if positioned
                .insert(*position, *definition)
                .is_some_and(|old| old != *definition)
            {
                return Err(KnowledgeError::Contradiction);
            }
        }
        let mut floors = members.clone();
        if floors.values().any(|count| *count == 0) {
            return Err(KnowledgeError::InvalidMultiplicity);
        }
        let mut position_counts = BTreeMap::new();
        for definition in positioned.values() {
            *position_counts.entry(*definition).or_insert(0_u32) += 1;
        }
        for (definition, count) in position_counts {
            let floor = floors.entry(definition).or_default();
            *floor = (*floor).max(count);
        }
        let residual = record
            .minimum
            .iter()
            .filter_map(|(definition, minimum)| {
                let remaining =
                    minimum.saturating_sub(floors.get(definition).copied().unwrap_or_default());
                (remaining > 0).then_some((*definition, remaining))
            })
            .collect::<BTreeMap<_, _>>();
        let floor_total = total(&floors)?;
        let necessary = floor_total
            .checked_add(total(&residual)?.saturating_sub(record.withdrawn))
            .ok_or(KnowledgeError::Contradiction)?;
        if necessary > record.count {
            return Err(KnowledgeError::Contradiction);
        }
        Ok(PartialZoneInventory {
            count: record.count,
            positions: positioned,
            floors,
            residual,
            withdrawn: record.withdrawn,
        })
    }
}

impl PartialZoneInventory {
    #[must_use]
    pub const fn count(&self) -> u32 {
        self.count
    }

    /// Permitted definition positions, counted from the top. These facts do
    /// not identify a physical card or authorize filling the remaining slots.
    #[must_use]
    pub const fn positions(&self) -> &BTreeMap<u32, CardDefId> {
        &self.positions
    }

    /// Bounds for a definition predicate. Unassigned cards may match or not;
    /// absent remembered definitions do not mean absent cards. The predicate
    /// must be pure and total for the containing view's validated definitions.
    ///
    /// The shared withdrawal allowance may have removed remembered matching
    /// copies or nonmatching copies, but cannot remove both groups' full
    /// allowance in one candidate. No concrete assignment enters this query.
    #[must_use]
    pub fn count_matching(&self, matches: impl Fn(CardDefId) -> bool) -> CardCountBounds {
        let mut matching_floor = 0;
        let mut other_floor = 0;
        let mut matching_residual = 0;
        let mut other_residual = 0;
        for (definition, count) in &self.floors {
            if matches(*definition) {
                matching_floor += count;
            } else {
                other_floor += count;
            }
        }
        for (definition, count) in &self.residual {
            if matches(*definition) {
                matching_residual += count;
            } else {
                other_residual += count;
            }
        }
        CardCountBounds {
            minimum: matching_floor + matching_residual.saturating_sub(self.withdrawn),
            maximum: self.count - other_floor - other_residual.saturating_sub(self.withdrawn),
        }
    }

    /// Per-definition quantities that must remain in this zone. These floors
    /// alone do not replace the stronger shared residual constraint.
    #[must_use]
    pub fn guaranteed_members(&self) -> BTreeMap<CardDefId, u32> {
        let mut members = self.floors.clone();
        for (definition, remaining) in &self.residual {
            let retained = remaining.saturating_sub(self.withdrawn);
            if retained > 0 {
                *members.entry(*definition).or_default() += retained;
            }
        }
        members
    }

    /// A complete multiset only when current constraints force its quantities.
    /// The returned key order is canonical metadata, not an in-game ordering.
    #[must_use]
    pub fn complete_members(&self) -> Option<BTreeMap<CardDefId, u32>> {
        let members = self.guaranteed_members();
        (members.values().sum::<u32>() == self.count).then_some(members)
    }

    /// An explicit known position, or the only definition possible in the
    /// remaining positions. A complete mixed multiset alone is not order.
    #[must_use]
    pub fn definition_at(&self, position: u32) -> Option<CardDefId> {
        if position >= self.count {
            return None;
        }
        if let Some(definition) = self.positions.get(&position) {
            return Some(*definition);
        }
        self.unpositioned_definition()
    }

    /// A complete ordered zone only when each position's definition is forced.
    /// Equal remaining copies need no private order; distinct remaining copies do.
    #[must_use]
    pub fn complete_order(&self) -> Option<Vec<CardDefId>> {
        let uniform = self.unpositioned_definition();
        (0..self.count)
            .map(|position| self.positions.get(&position).copied().or(uniform))
            .collect()
    }

    fn unpositioned_definition(&self) -> Option<CardDefId> {
        let mut members = self.complete_members()?;
        for definition in self.positions.values() {
            *members.get_mut(definition)? -= 1;
        }
        members.retain(|_, count| *count > 0);
        (members.len() == 1).then(|| *members.keys().next().expect("one definition"))
    }
}

fn total(members: &BTreeMap<CardDefId, u32>) -> Result<u32, KnowledgeError> {
    members.values().try_fold(0_u32, |sum, count| {
        sum.checked_add(*count).ok_or(KnowledgeError::Contradiction)
    })
}

#[cfg(test)]
#[path = "inventory_tests.rs"]
mod tests;
