//! Bounded mutations of a state whose owner discards it after any failure.
use crate::JournalError;

/// Counts the same mutation budget as an undo journal without storing inverses.
/// A failed transaction leaves partial mutations behind: its state must be
/// discarded. Recoverable command execution must use [`crate::UndoJournal`].
pub struct DisposableJournal<'a, S> {
    state: &'a mut S,
    entries: usize,
    maximum_entries: usize,
    active: bool,
}

impl<'a, S> DisposableJournal<'a, S> {
    #[must_use]
    pub const fn new(state: &'a mut S, maximum_entries: usize) -> Self {
        Self {
            state,
            entries: 0,
            maximum_entries,
            active: true,
        }
    }

    #[must_use]
    pub fn state(&self) -> &S {
        self.state
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.entries
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.entries == 0
    }

    /// Applies one mutation without preparing or retaining an inverse.
    ///
    /// # Errors
    /// Refuses an aborted or exhausted journal. A mutation failure aborts the
    /// journal and leaves its state invalid for further execution.
    pub fn apply<E>(
        &mut self,
        mutate: impl FnOnce(&mut S) -> Result<(), E>,
    ) -> Result<(), JournalError<E>> {
        self.check_capacity()?;
        self.entries += 1;
        mutate(self.state).map_err(|error| self.abort(JournalError::Domain(error)))
    }

    /// Validates an exchange, applies it and immediately drops the displaced value.
    ///
    /// # Errors
    /// Aborts on exhausted capacity or failed preparation. The exchange is
    /// infallible and must perform the same validated mutation as the undo path.
    pub fn apply_exchange<E, P, U>(
        &mut self,
        prepare: impl FnOnce(&S) -> Result<P, E>,
        exchange: impl FnOnce(&mut S, P) -> U,
    ) -> Result<(), JournalError<E>> {
        self.check_capacity()?;
        let prepared =
            prepare(self.state).map_err(|error| self.abort(JournalError::Domain(error)))?;
        self.entries += 1;
        drop(exchange(self.state, prepared));
        Ok(())
    }

    /// Checks staged state without changing the mutation count.
    ///
    /// # Errors
    /// Refuses an aborted journal and aborts on failed validation.
    pub fn validate<E>(
        &mut self,
        validate: impl FnOnce(&S) -> Result<(), E>,
    ) -> Result<(), JournalError<E>> {
        if !self.active {
            return Err(JournalError::Aborted);
        }
        validate(self.state).map_err(|error| self.abort(JournalError::Domain(error)))
    }

    pub fn commit(self) {}

    fn check_capacity<E>(&mut self) -> Result<(), JournalError<E>> {
        if !self.active {
            return Err(JournalError::Aborted);
        }
        if self.entries >= self.maximum_entries {
            return Err(self.abort(JournalError::CapacityExceeded));
        }
        Ok(())
    }

    fn abort<E>(&mut self, error: JournalError<E>) -> JournalError<E> {
        self.active = false;
        self.entries = 0;
        error
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_counts_mutations_and_refuses_callbacks_after_failure() {
        let mut state = 0;
        let mut journal = DisposableJournal::new(&mut state, 2);
        journal
            .apply::<()>(|state| {
                *state += 1;
                Ok(())
            })
            .unwrap();
        journal
            .apply_exchange::<(), _, _>(|state| Ok(*state + 1), |state, next| *state = next)
            .unwrap();
        assert_eq!(journal.len(), 2);
        assert_eq!(
            journal.apply::<()>(|_| panic!("over budget")),
            Err(JournalError::CapacityExceeded)
        );
        assert_eq!(
            journal.apply::<()>(|_| panic!("aborted")),
            Err(JournalError::Aborted)
        );
        journal.commit();
        assert_eq!(state, 2);
    }

    #[test]
    fn a_mutation_error_keeps_partial_state_only_for_disposal() {
        let mut state = 0;
        let mut journal = DisposableJournal::new(&mut state, 3);
        assert_eq!(
            journal.apply(|state| {
                *state = 7;
                Err("failed")
            }),
            Err(JournalError::Domain("failed"))
        );
        assert_eq!(
            journal.validate::<()>(|_| panic!("aborted")),
            Err(JournalError::Aborted)
        );
        journal.commit();
        assert_eq!(state, 7);
    }

    #[test]
    fn rejected_exchange_never_mutates_or_calls_the_exchange() {
        let mut state = 0;
        let mut journal = DisposableJournal::new(&mut state, 1);
        assert_eq!(
            journal.apply_exchange(|_| Err::<(), _>("invalid"), |_, ()| panic!("rejected")),
            Err(JournalError::Domain("invalid"))
        );
        journal.commit();
        assert_eq!(state, 0);
    }
}
