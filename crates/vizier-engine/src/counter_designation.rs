//! Once-per-incarnation counter change followed by an independent designation.
/// Games supply access to staged status and route both proposals through their
/// existing replacement/event owners. Counter prevention must not suppress status.
pub trait CounterDesignationHooks {
    type Error;
    fn is_designated(&self) -> bool;
    /// Propose counters using the game's counter replacement procedure.
    ///
    /// # Errors
    /// Returns the game's counter-proposal failure.
    fn change_counters(&mut self) -> Result<(), Self::Error>;
    /// Propose status independently of whether the counters were prevented.
    ///
    /// # Errors
    /// Returns the game's designation-proposal failure.
    fn designate(&mut self) -> Result<(), Self::Error>;
}

/// Propose the two changes only if the incarnation has not been designated.
///
/// # Errors
/// Propagates a proposal failure; callers own transaction rollback. A prevented
/// counter change is successful and still followed by the designation.
pub fn counter_then_designate<H: CounterDesignationHooks>(hooks: &mut H) -> Result<bool, H::Error> {
    if hooks.is_designated() {
        return Ok(false);
    }
    hooks.change_counters()?;
    hooks.designate()?;
    Ok(true)
}
