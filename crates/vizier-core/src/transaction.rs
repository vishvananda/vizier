use std::fmt;

pub trait Undo<S> {
    fn undo(self, state: &mut S);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JournalError<E> {
    Aborted,
    CapacityExceeded,
    Domain(E),
}

impl<E: fmt::Display> fmt::Display for JournalError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Aborted => formatter.write_str("transaction is already aborted"),
            Self::CapacityExceeded => formatter.write_str("transaction journal capacity exceeded"),
            Self::Domain(error) => error.fmt(formatter),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for JournalError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Domain(error) => Some(error),
            Self::Aborted | Self::CapacityExceeded => None,
        }
    }
}

pub struct UndoJournal<'a, S, U>
where
    U: Undo<S>,
{
    state: &'a mut S,
    entries: Vec<U>,
    maximum_entries: usize,
    active: bool,
}

impl<'a, S, U> UndoJournal<'a, S, U>
where
    U: Undo<S>,
{
    #[must_use]
    pub const fn new(state: &'a mut S, maximum_entries: usize) -> Self {
        Self {
            state,
            entries: Vec::new(),
            maximum_entries,
            active: true,
        }
    }

    #[must_use]
    pub fn state(&self) -> &S {
        self.state
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Prepares an inverse, then performs one fallible mutation.
    ///
    /// # Errors
    ///
    /// Rolls back the complete journal on a domain error, an exhausted entry
    /// budget, or an allocation failure. An already-rolled-back journal
    /// returns `Aborted`.
    pub fn apply<E>(
        &mut self,
        prepare: impl FnOnce(&S) -> Result<U, E>,
        mutate: impl FnOnce(&mut S) -> Result<(), E>,
    ) -> Result<(), JournalError<E>> {
        let undo = self.prepare_entry(prepare)?;
        self.entries.push(undo);
        if let Err(error) = mutate(self.state) {
            self.rollback_entries();
            return Err(JournalError::Domain(error));
        }
        Ok(())
    }

    /// Validates an exchange, then retains the displaced state as its inverse.
    ///
    /// Use this for ownership transfers that cannot fail after preparation.
    /// Preparation has read-only access; exchange runs without an intervening
    /// mutation and must return the complete inverse. No payload clone is needed.
    ///
    /// # Errors
    /// Rolls back on preparation failure or exhausted journal capacity. Capacity
    /// is reserved before either callback; an aborted journal calls neither.
    pub fn apply_exchange<E, P>(
        &mut self,
        prepare: impl FnOnce(&S) -> Result<P, E>,
        exchange: impl FnOnce(&mut S, P) -> U,
    ) -> Result<(), JournalError<E>> {
        let prepared = self.prepare_entry(prepare)?;
        self.entries.push(exchange(self.state, prepared));
        Ok(())
    }

    fn prepare_entry<E, P>(
        &mut self,
        prepare: impl FnOnce(&S) -> Result<P, E>,
    ) -> Result<P, JournalError<E>> {
        if !self.active {
            return Err(JournalError::Aborted);
        }
        if self.entries.len() >= self.maximum_entries || self.entries.try_reserve(1).is_err() {
            self.rollback_entries();
            return Err(JournalError::CapacityExceeded);
        }
        match prepare(self.state) {
            Ok(prepared) => Ok(prepared),
            Err(error) => {
                self.rollback_entries();
                Err(JournalError::Domain(error))
            }
        }
    }

    /// Checks the complete staged state before commit.
    ///
    /// # Errors
    ///
    /// Rolls back and returns the domain error when validation fails, or
    /// `Aborted` when a prior journal operation already rolled back.
    pub fn validate<E>(
        &mut self,
        validate: impl FnOnce(&S) -> Result<(), E>,
    ) -> Result<(), JournalError<E>> {
        if !self.active {
            return Err(JournalError::Aborted);
        }
        if let Err(error) = validate(self.state) {
            self.rollback_entries();
            return Err(JournalError::Domain(error));
        }
        Ok(())
    }

    pub fn commit(mut self) {
        self.active = false;
        self.entries.clear();
    }

    /// Commits while transferring rollback ownership to an in-process caller.
    /// Entries must be undone in reverse order against the same state lineage.
    #[must_use]
    pub fn commit_retaining(mut self) -> Vec<U> {
        self.active = false;
        std::mem::take(&mut self.entries)
    }

    pub fn rollback(mut self) {
        self.rollback_entries();
    }

    fn rollback_entries(&mut self) {
        while let Some(entry) = self.entries.pop() {
            entry.undo(self.state);
        }
        self.active = false;
    }
}

impl<S, U> Drop for UndoJournal<'_, S, U>
where
    U: Undo<S>,
{
    fn drop(&mut self) {
        if self.active {
            self.rollback_entries();
        }
    }
}

#[cfg(test)]
#[path = "transaction_exchange_tests.rs"]
mod exchange_tests;

#[cfg(test)]
mod tests {
    use crate::{DeterministicRng, EventSeq, GenerationalArena, Hash256, MatchId};

    use super::{JournalError, Undo, UndoJournal};

    #[derive(Clone)]
    enum Key {}

    #[derive(Clone)]
    struct State {
        value: i64,
        arena: GenerationalArena<Key, u32>,
        rng: DeterministicRng,
        event_cursor: EventSeq,
        hash: Hash256,
    }

    struct StateUndo(State);

    impl Undo<State> for StateUndo {
        fn undo(self, state: &mut State) {
            *state = self.0;
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct TestError;

    impl std::fmt::Display for TestError {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("test failure")
        }
    }

    impl std::error::Error for TestError {}

    #[test]
    fn retained_commit_transfers_reverse_order_rollback() {
        struct Restore(u32);
        impl super::Undo<u32> for Restore {
            fn undo(self, state: &mut u32) {
                *state = self.0;
            }
        }
        let mut state = 7;
        let mut journal = UndoJournal::new(&mut state, 2);
        for value in [11, 19] {
            journal
                .apply(
                    |state| Ok::<_, TestError>(Restore(*state)),
                    |state| {
                        *state = value;
                        Ok(())
                    },
                )
                .unwrap();
        }
        let entries = journal.commit_retaining();
        assert_eq!(
            state, 19,
            "dropping the journal must not roll back a commit"
        );
        for entry in entries.into_iter().rev() {
            super::Undo::undo(entry, &mut state);
        }
        assert_eq!(state, 7);
    }

    #[test]
    fn mutation_error_restores_every_checkpointed_resource() {
        let initial = State {
            value: 1,
            arena: GenerationalArena::new(),
            rng: DeterministicRng::new(MatchId([1; 16]), [2; 32], 3),
            event_cursor: EventSeq(4),
            hash: Hash256([5; 32]),
        };
        let mut state = initial.clone();
        let result = run_failing_transaction(&mut state);

        assert_eq!(result, Err(JournalError::Domain(TestError)));
        assert_state_eq(&state, &initial);
    }

    fn run_failing_transaction(state: &mut State) -> Result<(), JournalError<TestError>> {
        let mut journal = UndoJournal::new(state, 2);
        journal.apply(
            |state| Ok(StateUndo(state.clone())),
            |state| {
                state.value = 9;
                state.arena.insert(10).map_err(|_| TestError)?;
                state.rng.uniform_index(11).map_err(|_| TestError)?;
                state.event_cursor = EventSeq(12);
                state.hash = Hash256([13; 32]);
                Ok(())
            },
        )?;
        journal.apply(
            |state| Ok(StateUndo(state.clone())),
            |state| {
                state.value = 14;
                state.arena.insert(15).map_err(|_| TestError)?;
                state.rng.uniform_index(16).map_err(|_| TestError)?;
                Err(TestError)
            },
        )?;
        journal.commit();
        Ok(())
    }

    #[test]
    fn dropped_and_capacity_limited_journals_roll_back() {
        let mut state = State {
            value: 1,
            arena: GenerationalArena::new(),
            rng: DeterministicRng::new(MatchId([1; 16]), [2; 32], 0),
            event_cursor: EventSeq(0),
            hash: Hash256::ZERO,
        };
        {
            let mut journal = UndoJournal::new(&mut state, 1);
            journal
                .apply(
                    |state| Ok::<_, TestError>(StateUndo(state.clone())),
                    |state| {
                        state.value = 2;
                        Ok(())
                    },
                )
                .expect("first mutation");
        }
        assert_eq!(state.value, 1);

        let mut journal = UndoJournal::new(&mut state, 0);
        assert_eq!(
            journal.apply(
                |state| Ok::<_, TestError>(StateUndo(state.clone())),
                |_| Ok(())
            ),
            Err(JournalError::CapacityExceeded)
        );
    }

    fn assert_state_eq(actual: &State, expected: &State) {
        assert_eq!(actual.value, expected.value);
        assert_eq!(actual.arena.snapshot(), expected.arena.snapshot());
        assert_eq!(actual.rng.snapshot(), expected.rng.snapshot());
        assert_eq!(actual.event_cursor, expected.event_cursor);
        assert_eq!(actual.hash, expected.hash);
    }
}
