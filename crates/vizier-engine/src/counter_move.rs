//! Move counters only when both bound subjects exist and the donor can supply them.
/// Games bind subjects and route changes through their proposal/replacement owners.
pub trait CounterMoveHooks {
    type Error;
    fn subjects_available(&self) -> bool;
    fn available_counters(&self) -> i64;
    /// Remove the requested counters. A prevented removal reports zero.
    /// # Errors
    /// Propagates the game's proposal failure; the caller owns rollback.
    fn remove(&mut self, amount: i64) -> Result<i64, Self::Error>;
    /// Place the counters actually removed.
    /// # Errors
    /// Propagates the game's proposal failure; the caller owns rollback.
    fn place(&mut self, amount: i64) -> Result<(), Self::Error>;
}

/// Move a complete requested quantity, never manufacture counters from a missing donor.
/// # Errors
/// Propagates proposal failures. The caller stages both changes in one transaction
/// and runs state-based processing only after that transaction completes.
pub fn move_counters<H: CounterMoveHooks>(hooks: &mut H, amount: i64) -> Result<(), H::Error> {
    if amount <= 0 || !hooks.subjects_available() || hooks.available_counters() < amount {
        return Ok(());
    }
    let removed = hooks.remove(amount)?;
    if removed > 0 {
        hooks.place(removed)?;
    }
    Ok(())
}
