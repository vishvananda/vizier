//! Remove all counters from a game object's current counter bag.
use crate::ids::CounterKindId;

/// Game hooks for removing every counter currently on one object.
pub trait RemoveAllCountersHooks {
    type Error;

    fn subject_available(&self) -> bool;
    fn counter_kinds(&self) -> Vec<CounterKindId>;
    fn counter_count(&self, kind: CounterKindId) -> i64;
    /// Remove up to `amount` counters of one kind, through the game's event owner.
    ///
    /// # Errors
    /// Propagates the game's proposal failure; the caller owns rollback.
    fn remove(&mut self, kind: CounterKindId, amount: i64) -> Result<(), Self::Error>;
}

/// Remove every positive counter quantity from the available subject.
///
/// Counter kinds are visited once in stable numeric order. The game supplies
/// live quantities so prior mutations and replacement effects remain visible.
///
/// # Errors
/// Propagates the first game hook failure.
pub fn remove_all_counters<H: RemoveAllCountersHooks>(hooks: &mut H) -> Result<(), H::Error> {
    if !hooks.subject_available() {
        return Ok(());
    }

    let mut kinds = hooks.counter_kinds();
    kinds.sort_unstable();
    kinds.dedup();
    for kind in kinds {
        let amount = hooks.counter_count(kind);
        if amount > 0 {
            hooks.remove(kind, amount)?;
        }
    }
    Ok(())
}
