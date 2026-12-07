//! Additive replacement of a positive life gain, independent of game vocabulary.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifeGainError {
    InvalidIncrease,
    Overflow,
}

/// Apply each applicable increase once to one proposed gain. The game supplies
/// active, recipient-qualified increases; distinct gains call this separately.
/// A loss or zero change is not a gain and never consumes the increases.
///
/// # Errors
/// Rejects negative increases and checked integer overflow.
pub fn increase_life_gain(
    amount: i64,
    increases: impl IntoIterator<Item = i64>,
) -> Result<i64, LifeGainError> {
    if amount <= 0 {
        return Ok(amount);
    }
    increases.into_iter().try_fold(amount, |total, increase| {
        if increase < 0 {
            return Err(LifeGainError::InvalidIncrease);
        }
        total.checked_add(increase).ok_or(LifeGainError::Overflow)
    })
}
