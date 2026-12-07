use super::{Count, MAX_STATES, MAX_STEPS, MAX_WORD_WORK, Prepared, State, choose};
use crate::SimulationError;
use std::collections::BTreeMap;
use vizier_core::DeterministicRng;

impl Prepared {
    pub(super) fn count_layers(&self) -> Result<Vec<BTreeMap<State, Count>>, SimulationError> {
        let suffix = self.suffix_bounds();
        let mut layers = vec![BTreeMap::from([(State::default(), Count::ONE)])];
        let mut states = 1;
        let mut steps = 0;
        let mut word_work = 0;
        for (index, split) in self.splits.iter().enumerate() {
            let mut next = BTreeMap::new();
            for (state, ways) in layers.last().expect("initial layer") {
                for hand in self
                    .hand_range(split, *state, suffix[index + 1])
                    .into_iter()
                    .flatten()
                {
                    steps += 1;
                    if steps > MAX_STEPS {
                        return Err(SimulationError::WorkBudget);
                    }
                    let candidate = split.advance(*state, hand);
                    if !self.permits(candidate) {
                        continue;
                    }
                    let split_weight = split.weights[hand as usize];
                    word_work += ways.product_work(split_weight);
                    if word_work > MAX_WORD_WORK {
                        return Err(SimulationError::WorkBudget);
                    }
                    let weight = ways.multiply(split_weight)?;
                    let entry = next.entry(candidate).or_insert(Count::ZERO);
                    *entry = entry.add(weight)?;
                }
            }
            states += next.len();
            if states > MAX_STATES {
                return Err(SimulationError::WorkBudget);
            }
            if next.is_empty() {
                return Err(SimulationError::IncompleteKnowledge);
            }
            layers.push(next);
        }
        Ok(layers)
    }

    pub(super) fn draw_counts(
        &self,
        layers: &[BTreeMap<State, Count>],
        rng: &mut DeterministicRng,
    ) -> Result<Vec<u32>, SimulationError> {
        let terminal = layers
            .last()
            .ok_or(SimulationError::InvalidObservation)?
            .iter()
            .filter(|(state, _)| state.hand == self.hand_count)
            .map(|(state, count)| (*state, *count))
            .collect::<Vec<_>>();
        if terminal.is_empty() {
            return Err(SimulationError::IncompleteKnowledge);
        }
        let mut state = choose(&terminal, rng)?;
        let mut counts = vec![0; self.splits.len()];
        for (index, split) in self.splits.iter().enumerate().rev() {
            let mut choices = Vec::new();
            for hand in split.minimum..=split.maximum.min(state.hand) {
                let delta = split.advance(State::default(), hand);
                let (Some(hand_missing), Some(library_missing)) = (
                    state.hand_missing.checked_sub(delta.hand_missing),
                    state.library_missing.checked_sub(delta.library_missing),
                ) else {
                    continue;
                };
                let previous = State {
                    hand: state.hand - hand,
                    hand_missing,
                    library_missing,
                };
                if let Some(weight) = layers[index].get(&previous) {
                    choices.push((previous, weight.multiply(split.weights[hand as usize])?));
                }
            }
            let previous = choose(&choices, rng)?;
            counts[index] = state.hand - previous.hand;
            state = previous;
        }
        if state != State::default() {
            return Err(SimulationError::InvalidObservation);
        }
        Ok(counts)
    }
}
