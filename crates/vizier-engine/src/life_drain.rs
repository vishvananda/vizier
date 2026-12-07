//! Aggregate an ordered batch of resource losses into one beneficiary's gain.

/// The game plans each loss and reports the amount actually lost after its
/// rules apply. Planning must not run state-based actions between recipients.
pub trait LifeDrainHooks {
    type Player;
    type Error;

    /// Plan one loss, returning a nonnegative amount actually lost.
    ///
    /// # Errors
    /// Propagates the game's planning failure.
    fn lose_life(&mut self, player: &Self::Player, amount: i64) -> Result<i64, Self::Error>;

    /// Plan the beneficiary's gain, after every loss has been planned.
    ///
    /// # Errors
    /// Propagates the game's planning failure.
    fn gain_life(&mut self, player: &Self::Player, amount: i64) -> Result<(), Self::Error>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LifeDrainError<E> {
    InvalidAmount,
    Overflow,
    Hook(E),
}

/// Lose the specified amount for each selected recipient, then gain their
/// actual combined loss once. Zero loss produces no gain. Selection, team
/// relations, replacements and event vocabulary belong to the game hooks.
///
/// # Errors
/// Refuses negative requested or reported losses and aggregate overflow, and
/// propagates hook failures. The caller must discard a failed plan atomically.
pub fn drain_life<H: LifeDrainHooks>(
    hooks: &mut H,
    recipients: impl IntoIterator<Item = H::Player>,
    beneficiary: &H::Player,
    amount: i64,
) -> Result<i64, LifeDrainError<H::Error>> {
    if amount < 0 {
        return Err(LifeDrainError::InvalidAmount);
    }
    let mut total = 0_i64;
    for player in recipients {
        let lost = hooks
            .lose_life(&player, amount)
            .map_err(LifeDrainError::Hook)?;
        if lost < 0 {
            return Err(LifeDrainError::InvalidAmount);
        }
        total = total.checked_add(lost).ok_or(LifeDrainError::Overflow)?;
    }
    if total != 0 {
        hooks
            .gain_life(beneficiary, total)
            .map_err(LifeDrainError::Hook)?;
    }
    Ok(total)
}
