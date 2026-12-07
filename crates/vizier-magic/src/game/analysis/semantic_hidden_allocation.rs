//! Conditional uniform allocation of labelled copies to hidden zones, given
//! fixed positions, current rights and remembered missing-copy allowances.
//! Preparation belongs to a root world, outside reduced engine rollouts.

use super::allocation_count::{Count, MAX_CARDS};
use crate::recipient::knowledge::{ZoneKnowledge, ZoneKnowledgeRecord};
use crate::{SemanticHiddenRights, SimulationError};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::CardDefId;
use vizier_core::DeterministicRng;

#[path = "semantic_hidden_allocation_dp.rs"]
mod dp;
#[path = "semantic_hidden_allocation_support.rs"]
mod support;
pub(super) use support::hidden_zone_allocation_support;

const MAX_STATES: usize = 100_000;
const MAX_STEPS: usize = 1_000_000;
const MAX_WORD_WORK: usize = 20_000_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct State {
    hand: u32,
    hand_missing: u32,
    library_missing: u32,
}

struct Split {
    card: CardDefId,
    count: u32,
    hand_fixed: u32,
    library_fixed: u32,
    hand_memory: u32,
    library_memory: u32,
    minimum: u32,
    maximum: u32,
    weights: Vec<Count>,
}

impl Split {
    fn advance(&self, state: State, hand: u32) -> State {
        State {
            hand: state.hand + hand,
            hand_missing: state.hand_missing
                + self.hand_memory.saturating_sub(hand + self.hand_fixed),
            library_missing: state.library_missing
                + self
                    .library_memory
                    .saturating_sub(self.count - hand + self.library_fixed),
        }
    }
}

struct Prepared {
    splits: Vec<Split>,
    hand_slots: Vec<Option<CardDefId>>,
    library_slots: Vec<Option<CardDefId>>,
    hand_count: u32,
    hand_missing: u32,
    library_missing: u32,
}

struct Pinned {
    slots: Vec<Option<CardDefId>>,
    copies: BTreeMap<CardDefId, u32>,
}

pub(super) fn sample(
    pool: &BTreeMap<CardDefId, u32>,
    library: &ZoneKnowledge,
    hand: &ZoneKnowledge,
    rights: &SemanticHiddenRights,
    rng: &mut DeterministicRng,
) -> Result<(Vec<CardDefId>, Vec<CardDefId>), SimulationError> {
    let prepared = Prepared::new(pool, library.record(), hand.record(), rights)?;
    for boundary in [true, false] {
        let counts = prepared
            .splits
            .iter()
            .map(|split| {
                if boundary {
                    split.minimum
                } else {
                    split.maximum
                }
            })
            .collect::<Vec<_>>();
        if counts.iter().sum::<u32>() == prepared.hand_count {
            let state = prepared
                .splits
                .iter()
                .zip(&counts)
                .fold(State::default(), |state, (split, hand)| {
                    split.advance(state, *hand)
                });
            if state.hand_missing > prepared.hand_missing
                || state.library_missing > prepared.library_missing
            {
                return Err(SimulationError::IncompleteKnowledge);
            }
            return prepared.materialize(&counts, rng);
        }
    }
    if prepared.splits.iter().all(|split| {
        split.minimum == 0
            && split.maximum == split.count
            && split.hand_memory <= split.hand_fixed
            && split.library_memory <= split.library_fixed
    }) {
        return prepared.unconstrained(rng);
    }
    let layers = prepared.count_layers()?;
    let allocations = prepared.draw_counts(&layers, rng)?;
    prepared.materialize(&allocations, rng)
}

impl Prepared {
    fn unconstrained(
        &self,
        rng: &mut DeterministicRng,
    ) -> Result<(Vec<CardDefId>, Vec<CardDefId>), SimulationError> {
        let mut cards = self
            .splits
            .iter()
            .flat_map(|split| std::iter::repeat_n(split.card, split.count as usize))
            .collect::<Vec<_>>();
        super::shuffle(&mut cards, rng).ok_or(SimulationError::WorkBudget)?;
        let library = cards.split_off(self.hand_count as usize);
        Ok((
            fill(&self.library_slots, library)?,
            fill(&self.hand_slots, cards)?,
        ))
    }

    fn new(
        pool: &BTreeMap<CardDefId, u32>,
        library: &ZoneKnowledgeRecord,
        hand: &ZoneKnowledgeRecord,
        rights: &SemanticHiddenRights,
    ) -> Result<Self, SimulationError> {
        Self::prepare(pool, library, hand, rights, true)
    }

    fn prepare(
        pool: &BTreeMap<CardDefId, u32>,
        library: &ZoneKnowledgeRecord,
        hand: &ZoneKnowledgeRecord,
        rights: &SemanticHiddenRights,
        count_weights: bool,
    ) -> Result<Self, SimulationError> {
        let mut remaining = pool.clone();
        let mut library_positions = library.positions.clone();
        for (position, card) in &rights.library_positions {
            if library_positions
                .insert(*position, *card)
                .is_some_and(|old| old != *card)
            {
                return Err(SimulationError::InvalidObservation);
            }
        }
        let library_pins = pin(&mut remaining, library.count, &library_positions)?;
        let hand_pins = pin(&mut remaining, hand.count, &hand.positions)?;
        let total = pool
            .values()
            .try_fold(0_u32, |sum, count| sum.checked_add(*count))
            .ok_or(SimulationError::WorkBudget)?;
        if total > MAX_CARDS {
            return Err(SimulationError::WorkBudget);
        }
        if total != library.count + hand.count {
            return Err(SimulationError::InvalidObservation);
        }
        let cards = pool
            .iter()
            .filter_map(|(card, count)| (*count > 0).then_some(card))
            .chain(library.minimum.keys())
            .chain(hand.minimum.keys())
            .chain(rights.library_members.keys())
            .chain(rights.hand_members.keys())
            .copied()
            .collect::<BTreeSet<_>>();
        let mut splits = Vec::new();
        for card in cards {
            let count = remaining.get(&card).copied().unwrap_or(0);
            let hand_pinned = hand_pins.copies.get(&card).copied().unwrap_or(0);
            let library_pinned = library_pins.copies.get(&card).copied().unwrap_or(0);
            let minimum = rights
                .hand_members
                .get(&card)
                .copied()
                .unwrap_or(0)
                .saturating_sub(hand_pinned);
            // Unpositioned rights name distinct cards beyond every positioned
            // right, but may overlap remembered fixed positions.
            let right_positions = rights
                .library_positions
                .values()
                .filter(|value| **value == card)
                .count();
            let library_required = rights
                .library_members
                .get(&card)
                .copied()
                .unwrap_or(0)
                .checked_add(
                    u32::try_from(right_positions).map_err(|_| SimulationError::WorkBudget)?,
                )
                .ok_or(SimulationError::WorkBudget)?
                .saturating_sub(library_pinned);
            let maximum = count
                .checked_sub(library_required)
                .ok_or(SimulationError::InvalidObservation)?;
            if minimum > maximum {
                return Err(SimulationError::InvalidObservation);
            }
            splits.push(Split {
                card,
                count,
                hand_fixed: hand_pinned,
                library_fixed: library_pinned,
                hand_memory: hand.minimum.get(&card).copied().unwrap_or(0),
                library_memory: library.minimum.get(&card).copied().unwrap_or(0),
                minimum,
                maximum,
                weights: if count_weights {
                    Count::binomials(count)?
                } else {
                    Vec::new()
                },
            });
        }
        Ok(Self {
            splits,
            hand_count: hand.count
                - u32::try_from(hand.positions.len()).map_err(|_| SimulationError::WorkBudget)?,
            hand_slots: hand_pins.slots,
            library_slots: library_pins.slots,
            hand_missing: hand.withdrawn,
            library_missing: library.withdrawn,
        })
    }

    fn permits(&self, candidate: State) -> bool {
        candidate.hand <= self.hand_count
            && candidate.hand_missing <= self.hand_missing
            && candidate.library_missing <= self.library_missing
    }

    fn suffix_bounds(&self) -> Vec<(u32, u32)> {
        let mut suffix = vec![(0_u32, 0_u32); self.splits.len() + 1];
        for (index, split) in self.splits.iter().enumerate().rev() {
            suffix[index] = (
                suffix[index + 1].0 + split.minimum,
                suffix[index + 1].1 + split.maximum,
            );
        }
        suffix
    }

    fn hand_range(
        &self,
        split: &Split,
        state: State,
        remaining: (u32, u32),
    ) -> Option<std::ops::RangeInclusive<u32>> {
        if state.hand + remaining.0 > self.hand_count {
            return None;
        }
        let minimum = split
            .minimum
            .max(self.hand_count.saturating_sub(state.hand + remaining.1));
        let maximum = split
            .maximum
            .min(self.hand_count.saturating_sub(state.hand + remaining.0));
        (minimum <= maximum).then_some(minimum..=maximum)
    }

    fn materialize(
        &self,
        counts: &[u32],
        rng: &mut DeterministicRng,
    ) -> Result<(Vec<CardDefId>, Vec<CardDefId>), SimulationError> {
        let mut hand = Vec::new();
        let mut library = Vec::new();
        for (split, count) in self.splits.iter().zip(counts) {
            hand.extend(std::iter::repeat_n(split.card, *count as usize));
            library.extend(std::iter::repeat_n(
                split.card,
                (split.count - count) as usize,
            ));
        }
        super::shuffle(&mut hand, rng).ok_or(SimulationError::WorkBudget)?;
        super::shuffle(&mut library, rng).ok_or(SimulationError::WorkBudget)?;
        Ok((
            fill(&self.library_slots, library)?,
            fill(&self.hand_slots, hand)?,
        ))
    }
}

fn fill(
    slots: &[Option<CardDefId>],
    mut cards: Vec<CardDefId>,
) -> Result<Vec<CardDefId>, SimulationError> {
    let result = slots
        .iter()
        .map(|slot| slot.or_else(|| cards.pop()))
        .collect::<Option<Vec<_>>>()
        .ok_or(SimulationError::InvalidObservation)?;
    if !cards.is_empty() {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(result)
}

fn pin(
    remaining: &mut BTreeMap<CardDefId, u32>,
    count: u32,
    positions: &BTreeMap<u32, CardDefId>,
) -> Result<Pinned, SimulationError> {
    let mut slots = vec![None; count as usize];
    let mut fixed = BTreeMap::new();
    for (position, card) in positions {
        let slot = slots
            .get_mut(*position as usize)
            .ok_or(SimulationError::InvalidObservation)?;
        if !super::take(remaining, *card) {
            return Err(SimulationError::InvalidObservation);
        }
        *slot = Some(*card);
        *fixed.entry(*card).or_default() += 1;
    }
    Ok(Pinned {
        slots,
        copies: fixed,
    })
}

fn choose(
    weights: &[(State, Count)],
    rng: &mut DeterministicRng,
) -> Result<State, SimulationError> {
    let sum = weights
        .iter()
        .try_fold(Count::ZERO, |sum, (_, weight)| sum.add(*weight))?;
    let mut ticket = sum.draw(rng)?;
    for (state, weight) in weights {
        if ticket.compare(*weight) == Ordering::Less {
            return Ok(*state);
        }
        ticket = ticket.subtract(*weight)?;
    }
    Err(SimulationError::InvalidObservation)
}

#[cfg(test)]
#[path = "semantic_hidden_allocation_tests.rs"]
mod tests;
