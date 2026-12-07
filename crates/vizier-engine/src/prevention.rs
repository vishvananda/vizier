//! Ordered consumption of an admitted prevention pool.
//!
//! Games select eligible recipients and order competing effects. This procedure
//! only spends one pool across those recipients, preserving their supplied order.
//! Amounts and the initial shield must already be validated as nonnegative.
use vizier_core::{CheckedI64, NumericOverflow};

/// Quantity access that leaves the recipient's identity and damage riders intact.
pub trait DamageAmount {
    fn amount(&self) -> CheckedI64;
    fn set_amount(&mut self, amount: CheckedI64);
}

impl DamageAmount for CheckedI64 {
    fn amount(&self) -> CheckedI64 {
        *self
    }
    fn set_amount(&mut self, amount: CheckedI64) {
        *self = amount;
    }
}

/// A pool can span several assignments without restarting its allowance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shield {
    remaining: CheckedI64,
    prevented: CheckedI64,
}

impl Shield {
    #[must_use]
    pub const fn new(amount: CheckedI64) -> Self {
        Self {
            remaining: amount,
            prevented: CheckedI64::ZERO,
        }
    }

    #[must_use]
    pub const fn remaining(&self) -> CheckedI64 {
        self.remaining
    }

    #[must_use]
    pub const fn prevented(&self) -> CheckedI64 {
        self.prevented
    }

    /// Consume this pool across the eligible recipients. Selection, removal of
    /// zero recipients, mutation journaling and rollback belong to the caller.
    ///
    /// # Errors
    /// Returns numeric overflow if damage or shield arithmetic is unrepresentable.
    pub fn apply<'a, D: DamageAmount + 'a>(
        &mut self,
        recipients: impl IntoIterator<Item = &'a mut D>,
    ) -> Result<(), NumericOverflow> {
        for recipient in recipients {
            let amount = recipient.amount();
            let applied = amount.min(self.remaining);
            recipient.set_amount(amount.checked_sub(applied)?);
            self.remaining = self.remaining.checked_sub(applied)?;
            self.prevented = self.prevented.checked_add(applied)?;
        }
        Ok(())
    }
}

/// Select the first ambiguous affected group in the supplied player order.
/// Group ordering and authority remain game-owned; unknown authorities are skipped.
pub fn first_affected<'a, P: Eq, K: Ord, V>(
    players: &[P],
    groups: &'a std::collections::BTreeMap<K, V>,
    ambiguous: impl Fn(&V) -> bool,
    owner: impl Fn(&K, &V) -> Option<P>,
    order: impl Fn(&K, &V) -> u64,
) -> Option<(&'a K, &'a V)> {
    players.iter().find_map(|player| {
        groups
            .iter()
            .filter(|(key, values)| {
                ambiguous(values) && owner(key, values).as_ref() == Some(player)
            })
            .min_by_key(|(key, values)| (order(key, values), *key))
    })
}

#[cfg(test)]
#[path = "prevention_tests.rs"]
mod tests;
