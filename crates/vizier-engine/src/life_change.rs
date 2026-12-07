//! Checked life changes with game-supplied gain restrictions.

/// Rules that may prohibit a life change.
pub trait LifeChangeHooks {
    type Player;
    type Error;

    /// # Errors
    /// Returns the game hook error when the restriction query cannot be evaluated.
    fn gain_allowed(&self, player: &Self::Player) -> Result<bool, Self::Error>;

    /// # Errors
    /// Returns the game hook error when the loss restriction query cannot be evaluated.
    fn loss_allowed(&self, _player: &Self::Player) -> Result<bool, Self::Error> {
        Ok(true)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LifeChangeError<E> {
    Hook(E),
    Overflow,
}

/// Plan one change from the caller's current or already-planned total.
/// A prohibited gain produces no event, even if the proposed addition would overflow.
/// The caller commits an event only for `Some`, preserving instruction order.
///
/// # Errors
/// Returns `Hook` if the gain restriction query fails, or `Overflow` if an
/// allowed change would exceed the signed life-total range.
pub fn change<H: LifeChangeHooks>(
    hooks: &H,
    player: &H::Player,
    before: i64,
    amount: i64,
) -> Result<Option<i64>, LifeChangeError<H::Error>> {
    if amount == 0
        || (amount > 0 && !hooks.gain_allowed(player).map_err(LifeChangeError::Hook)?)
        || (amount < 0 && !hooks.loss_allowed(player).map_err(LifeChangeError::Hook)?)
    {
        return Ok(None);
    }
    before
        .checked_add(amount)
        .map(Some)
        .ok_or(LifeChangeError::Overflow)
}

/// Derive both sides of an exchange from the same starting totals.
/// A prohibited side ends the exchange before any proposal is constructed.
///
/// # Errors
/// Returns the applicable hook error or an unrepresentable signed delta.
pub fn exchange<H: LifeChangeHooks>(
    hooks: &H,
    [(first, before_first), (second, before_second)]: [(&H::Player, i64); 2],
) -> Result<Option<[i64; 2]>, LifeChangeError<H::Error>> {
    let (gaining, losing) = match before_first.cmp(&before_second) {
        std::cmp::Ordering::Less => (first, second),
        std::cmp::Ordering::Greater => (second, first),
        std::cmp::Ordering::Equal => return Ok(None),
    };
    if !hooks.gain_allowed(gaining).map_err(LifeChangeError::Hook)?
        || !hooks.loss_allowed(losing).map_err(LifeChangeError::Hook)?
    {
        return Ok(None);
    }
    let first_delta = before_second
        .checked_sub(before_first)
        .ok_or(LifeChangeError::Overflow)?;
    let second_delta = first_delta.checked_neg().ok_or(LifeChangeError::Overflow)?;
    Ok(Some([first_delta, second_delta]))
}
