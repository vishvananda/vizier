//! Rollback ownership is independent of canonical event hashing.
use super::{EventApplyError, MagicState, MagicUndo};
use vizier_core::{DisposableJournal, JournalError, UndoJournal};

pub(super) enum Journal<'a> {
    Recoverable(UndoJournal<'a, MagicState, MagicUndo>),
    Disposable(DisposableJournal<'a, MagicState>),
}

impl<'a> Journal<'a> {
    pub(super) fn new(state: &'a mut MagicState, maximum_entries: usize) -> Self {
        Self::Recoverable(UndoJournal::new(state, maximum_entries))
    }

    pub(super) fn new_disposable(state: &'a mut MagicState, maximum_entries: usize) -> Self {
        Self::Disposable(DisposableJournal::new(state, maximum_entries))
    }

    pub(super) fn state(&self) -> &MagicState {
        match self {
            Self::Recoverable(journal) => journal.state(),
            Self::Disposable(journal) => journal.state(),
        }
    }

    pub(super) fn len(&self) -> usize {
        match self {
            Self::Recoverable(journal) => journal.len(),
            Self::Disposable(journal) => journal.len(),
        }
    }

    pub(super) fn apply(
        &mut self,
        prepare: impl FnOnce(&MagicState) -> Result<MagicUndo, EventApplyError>,
        mutate: impl FnOnce(&mut MagicState) -> Result<(), EventApplyError>,
    ) -> Result<(), JournalError<EventApplyError>> {
        match self {
            Self::Recoverable(journal) => journal.apply(prepare, mutate),
            Self::Disposable(journal) => journal.apply(mutate),
        }
    }

    pub(super) fn apply_exchange<P>(
        &mut self,
        prepare: impl FnOnce(&MagicState) -> Result<P, EventApplyError>,
        exchange: impl FnOnce(&mut MagicState, P) -> MagicUndo,
    ) -> Result<(), JournalError<EventApplyError>> {
        match self {
            Self::Recoverable(journal) => journal.apply_exchange(prepare, exchange),
            Self::Disposable(journal) => journal.apply_exchange(prepare, exchange),
        }
    }

    pub(super) fn validate(
        &mut self,
        validate: impl FnOnce(&MagicState) -> Result<(), EventApplyError>,
    ) -> Result<(), JournalError<EventApplyError>> {
        match self {
            Self::Recoverable(journal) => journal.validate(validate),
            Self::Disposable(journal) => journal.validate(validate),
        }
    }

    pub(super) fn commit(self) {
        match self {
            Self::Recoverable(journal) => journal.commit(),
            Self::Disposable(journal) => journal.commit(),
        }
    }

    #[cfg(feature = "search-journal-experiment")]
    pub(super) fn commit_retaining(self) -> Vec<MagicUndo> {
        match self {
            Self::Recoverable(journal) => journal.commit_retaining(),
            Self::Disposable(_) => unreachable!("disposable transaction cannot retain inverses"),
        }
    }
}
