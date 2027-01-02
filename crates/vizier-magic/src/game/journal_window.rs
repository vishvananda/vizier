//! Keep a bounded tail of the journal in a match that a host records itself.
//!
//! A checkpoint holds the journal that the engine holds, so a long match that
//! keeps all of it writes more with each command. A host that stores every
//! committed batch elsewhere needs only the recent ones here: for owners that
//! follow the match from batch to batch, and for a command sent twice.
use super::{MagicEngine, ReplayError, share_state};
use vizier_core::StateRevision;

impl MagicEngine {
    /// Drops the batches that lead up to `revision` and the receipts of the
    /// commands given before it. The journal then starts at that revision, and
    /// the state there becomes its base. The position does not change.
    ///
    /// An open command may still read its own batches, so nothing happens
    /// until it is over. A revision at which no batch of this journal starts
    /// drops nothing either.
    ///
    /// # Errors
    /// Rejects a journal that does not replay to the new base. The engine is
    /// then unchanged.
    ///
    /// # Panics
    /// Panics if another thread panicked while it held the base state.
    pub fn forget_journal_before(&mut self, revision: StateRevision) -> Result<(), ReplayError> {
        if self.in_flight.is_some() || self.boundary_work.is_some() {
            return Ok(());
        }
        let Some(count) = self
            .batches
            .iter()
            .position(|batch| batch.base_revision == revision)
        else {
            return Ok(());
        };
        if count > 0 {
            let base = self
                .journal_base_state
                .as_ref()
                .unwrap_or(&self.initial_state);
            let base = base.lock().expect("journal base state").clone();
            let base = Self::production_replay(base, &self.batches[..count])?;
            self.journal_base_state = Some(share_state(base));
            self.batches.drain(..count);
        }
        // A command that was sent again after its receipt went is refused as
        // out of date. That refusal leaves nothing behind.
        self.idempotency
            .retain(|_, stored| stored.meta.base_revision >= revision);
        Ok(())
    }
}

#[cfg(test)]
#[path = "journal_window_tests.rs"]
mod tests;
