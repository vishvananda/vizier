//! Checked action counts over game-owned storage and reset intervals.
use std::collections::BTreeMap;
use vizier_core::CheckedI64;

/// Games retain their count vocabulary, quantity bounds and turn clock.
pub trait UsageAccess<K: Copy> {
    type Error;
    fn count(&self, kind: K) -> CheckedI64;
    /// A refused write must leave the count unchanged.
    /// # Errors
    /// Refuses quantities outside the game's bounds with its native error.
    fn set_count(&mut self, kind: K, count: CheckedI64) -> Result<(), Self::Error>;
    /// Zero usage is always admissible; clearing is infallible.
    fn clear_count(&mut self, kind: K);
    fn overflow() -> Self::Error;
}

/// Record an amount atomically, preserving the game's refusal domain.
/// # Errors
/// Refuses arithmetic overflow or a quantity rejected by the storage hook.
pub fn record<K: Copy, U: UsageAccess<K>>(
    usage: &mut U,
    kind: K,
    amount: CheckedI64,
) -> Result<(), U::Error> {
    let count = usage
        .count(kind)
        .checked_add(amount)
        .map_err(|_| U::overflow())?;
    usage.set_count(kind, count)
}

/// Clear exactly the kinds whose game-defined interval has ended.
pub fn reset<K: Copy, U: UsageAccess<K>>(usage: &mut U, kinds: impl IntoIterator<Item = K>) {
    for kind in kinds {
        usage.clear_count(kind);
    }
}

/// Canonical sparse storage for games that do not retain an existing field layout.
/// Zero is absence; negative quantities are refused before mutation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageBag<K> {
    counts: BTreeMap<K, CheckedI64>,
}
impl<K> Default for UsageBag<K> {
    fn default() -> Self {
        Self {
            counts: BTreeMap::new(),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageError {
    NegativeCount,
    Overflow,
}
impl<K: Copy + Ord> UsageAccess<K> for UsageBag<K> {
    type Error = UsageError;
    fn count(&self, kind: K) -> CheckedI64 {
        self.counts.get(&kind).copied().unwrap_or(CheckedI64::ZERO)
    }
    fn set_count(&mut self, kind: K, count: CheckedI64) -> Result<(), UsageError> {
        if count < CheckedI64::ZERO {
            return Err(UsageError::NegativeCount);
        }
        if count == CheckedI64::ZERO {
            self.counts.remove(&kind);
        } else {
            self.counts.insert(kind, count);
        }
        Ok(())
    }
    fn clear_count(&mut self, kind: K) {
        self.counts.remove(&kind);
    }
    fn overflow() -> UsageError {
        UsageError::Overflow
    }
}
