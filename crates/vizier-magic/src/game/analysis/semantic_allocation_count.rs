//! Exact bounded counts of labelled hidden-card allocations. At most 2,048
//! cards yield at most 2^2,048 subsets; one extra word permits binomial
//! recurrence intermediates. Sampling uses integer rejection on both targets.

use std::cmp::Ordering;

use crate::SimulationError;
use vizier_core::DeterministicRng;

pub(super) const MAX_CARDS: u32 = crate::recipient::knowledge::MAX_ZONE_KNOWLEDGE_CARDS * 2;
const WORDS: usize = 33;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Count([u64; WORDS]);

impl Count {
    pub(super) const ZERO: Self = Self([0; WORDS]);
    pub(super) const ONE: Self = Self::small(1);

    const fn small(value: u64) -> Self {
        let mut words = [0; WORDS];
        words[0] = value;
        Self(words)
    }

    pub(super) fn add(self, other: Self) -> Result<Self, SimulationError> {
        let mut result = Self::ZERO;
        let mut carry = 0_u128;
        for (index, word) in result.0.iter_mut().enumerate() {
            let sum = u128::from(self.0[index]) + u128::from(other.0[index]) + carry;
            *word = u64::try_from(sum & u128::from(u64::MAX)).expect("masked word");
            carry = sum >> 64;
        }
        if carry != 0 {
            return Err(SimulationError::WorkBudget);
        }
        Ok(result)
    }

    pub(super) fn multiply(self, other: Self) -> Result<Self, SimulationError> {
        let mut result = Self::ZERO;
        let right_words = other.used();
        for left in 0..self.used() {
            let mut carry = 0_u128;
            for right in 0..right_words {
                let slot = left + right;
                if slot >= WORDS {
                    return Err(SimulationError::WorkBudget);
                }
                let value = u128::from(self.0[left]) * u128::from(other.0[right])
                    + u128::from(result.0[slot])
                    + carry;
                result.0[slot] = u64::try_from(value & u128::from(u64::MAX)).expect("masked word");
                carry = value >> 64;
            }
            let mut slot = left + right_words;
            while carry != 0 {
                if slot >= WORDS {
                    return Err(SimulationError::WorkBudget);
                }
                let value = u128::from(result.0[slot]) + carry;
                result.0[slot] = u64::try_from(value & u128::from(u64::MAX)).expect("masked word");
                carry = value >> 64;
                slot += 1;
            }
        }
        Ok(result)
    }

    pub(super) fn product_work(self, other: Self) -> usize {
        self.used() * other.used() + WORDS
    }

    pub(super) fn subtract(self, other: Self) -> Result<Self, SimulationError> {
        if self.compare(other) == Ordering::Less {
            return Err(SimulationError::InvalidObservation);
        }
        let mut result = Self::ZERO;
        let mut borrow = false;
        for (index, word) in result.0.iter_mut().enumerate() {
            let (difference, first) = self.0[index].overflowing_sub(other.0[index]);
            let (difference, second) = difference.overflowing_sub(u64::from(borrow));
            *word = difference;
            borrow = first || second;
        }
        Ok(result)
    }

    fn divide_small(self, divisor: u64) -> Result<Self, SimulationError> {
        if divisor == 0 {
            return Err(SimulationError::InvalidObservation);
        }
        let mut result = Self::ZERO;
        let mut remainder = 0_u128;
        for index in (0..WORDS).rev() {
            let value = (remainder << 64) | u128::from(self.0[index]);
            result.0[index] = u64::try_from(value / u128::from(divisor)).expect("word quotient");
            remainder = value % u128::from(divisor);
        }
        if remainder != 0 {
            return Err(SimulationError::InvalidObservation);
        }
        Ok(result)
    }

    fn used(self) -> usize {
        self.0
            .iter()
            .rposition(|word| *word != 0)
            .map_or(0, |index| index + 1)
    }

    pub(super) fn compare(self, other: Self) -> Ordering {
        self.0.iter().rev().cmp(other.0.iter().rev())
    }

    /// An unbiased integer below the exact allocation count. No f64 math or
    /// platform math library participates in a branch decision.
    pub(super) fn draw(self, rng: &mut DeterministicRng) -> Result<Self, SimulationError> {
        let Some(top) = self.used().checked_sub(1) else {
            return Err(SimulationError::InvalidObservation);
        };
        let bits = top * 64 + (64 - self.0[top].leading_zeros() as usize);
        for _ in 0..128 {
            let mut candidate = Self::ZERO;
            for chunk in 0..bits.div_ceil(32) {
                let width = (bits - chunk * 32).min(32);
                let value = rng
                    .uniform_index(1_u64 << width)
                    .map_err(|_| SimulationError::WorkBudget)?
                    .result;
                candidate.0[chunk / 2] |= value << ((chunk % 2) * 32);
            }
            if candidate.compare(self) == Ordering::Less {
                return Ok(candidate);
            }
        }
        Err(SimulationError::WorkBudget)
    }

    pub(super) fn binomials(n: u32) -> Result<Vec<Self>, SimulationError> {
        if n > MAX_CARDS {
            return Err(SimulationError::WorkBudget);
        }
        let mut result = vec![Self::ONE];
        for k in 1..=n {
            let next = result
                .last()
                .copied()
                .expect("nonempty")
                .multiply(Self::small(u64::from(n - k + 1)))?
                .divide_small(u64::from(k))?;
            result.push(next);
        }
        Ok(result)
    }

    #[cfg(test)]
    pub(super) fn as_u128(self) -> Option<u128> {
        (self.used() <= 2).then(|| u128::from(self.0[0]) | (u128::from(self.0[1]) << 64))
    }
}

#[cfg(test)]
#[path = "semantic_allocation_count_tests.rs"]
mod tests;
