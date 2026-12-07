use std::fmt;

use crate::{CanonicalEncode, CanonicalHasher};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CheckedI64(i64);

impl CheckedI64 {
    pub const ZERO: Self = Self(0);

    #[must_use]
    pub const fn new(value: i64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> i64 {
        self.0
    }

    /// Adds two rules values without wrapping or saturating.
    ///
    /// # Errors
    ///
    /// Returns `NumericOverflow` when the result does not fit `i64`.
    pub fn checked_add(self, other: Self) -> Result<Self, NumericOverflow> {
        self.0.checked_add(other.0).map(Self).ok_or(NumericOverflow)
    }

    /// Subtracts two rules values without wrapping or saturating.
    ///
    /// # Errors
    ///
    /// Returns `NumericOverflow` when the result does not fit `i64`.
    pub fn checked_sub(self, other: Self) -> Result<Self, NumericOverflow> {
        self.0.checked_sub(other.0).map(Self).ok_or(NumericOverflow)
    }
}

impl CanonicalEncode for CheckedI64 {
    fn encode_canonical(&self, hasher: &mut CanonicalHasher) {
        hasher.i64(self.0);
    }
}

impl From<i64> for CheckedI64 {
    fn from(value: i64) -> Self {
        Self::new(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumericOverflow;

impl fmt::Display for NumericOverflow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("rules arithmetic overflow")
    }
}

impl std::error::Error for NumericOverflow {}

#[cfg(test)]
mod tests {
    use super::{CheckedI64, NumericOverflow};

    #[test]
    fn arithmetic_fails_instead_of_wrapping() {
        assert_eq!(
            CheckedI64::new(i64::MAX).checked_add(CheckedI64::new(1)),
            Err(NumericOverflow)
        );
        assert_eq!(
            CheckedI64::new(4)
                .checked_sub(CheckedI64::new(7))
                .map(CheckedI64::get),
            Ok(-3)
        );
    }
}
