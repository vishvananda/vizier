//! Identity mapping for production permanent state. This preserves facts without
//! interpreting damage, changing tap epochs or replaying historical combat.
use super::{DamageState, PermanentState};

#[cfg(test)]
#[path = "entity_permanent_mapping_tests.rs"]
mod tests;

impl<R, E> DamageState<R, E> {
    /// Map every retained source and optional damage event, preserving order.
    /// The caller owns visibility, size limits and local binding validation.
    ///
    /// # Errors
    /// Returns the first missing or rejected binding without changing this value.
    pub fn try_map_references<R2, E2, X>(
        &self,
        mut reference: impl FnMut(&R) -> Result<R2, X>,
        mut event: impl FnMut(&E) -> Result<E2, X>,
    ) -> Result<DamageState<R2, E2>, X> {
        Ok(DamageState {
            marked: self.marked,
            deathtouch_sources: self
                .deathtouch_sources
                .iter()
                .map(&mut reference)
                .collect::<Result<_, _>>()?,
            last_marked_at: self.last_marked_at.as_ref().map(&mut event).transpose()?,
        })
    }
}

impl<R, T, E, U> PermanentState<R, T, E, U> {
    /// Rebind retained object, timestamp, event and turn identities. Distinct
    /// fields remain distinct even when their values coincide. A root importer
    /// must preserve shared bindings and relative order across the entire graph.
    /// This mapper neither allocates local identities nor validates a full root.
    ///
    /// # Errors
    /// Returns the first rejected binding without mutating this value.
    pub fn try_map_references<R2, T2, E2, U2, X>(
        &self,
        reference: impl FnMut(&R) -> Result<R2, X>,
        mut timestamp: impl FnMut(&T) -> Result<T2, X>,
        event: impl FnMut(&E) -> Result<E2, X>,
        mut turn: impl FnMut(&U) -> Result<U2, X>,
    ) -> Result<PermanentState<R2, T2, E2, U2>, X> {
        Ok(PermanentState {
            base_controller: self.base_controller,
            controlled_since: timestamp(&self.controlled_since)?,
            tapped: self.tapped,
            tap_state_epoch: timestamp(&self.tap_state_epoch)?,
            phased_out: self.phased_out,
            damage: self.damage.try_map_references(reference, event)?,
            battlefield_timestamp: timestamp(&self.battlefield_timestamp)?,
            last_declared_attacker_turn: self
                .last_declared_attacker_turn
                .as_ref()
                .map(&mut turn)
                .transpose()?,
        })
    }
}
