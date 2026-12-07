//! Benchmark-only ownership of the production reducer's existing inverses.
use std::cell::RefCell;

use super::{MagicState, MagicUndo};
use vizier_core::Undo;

struct Capture {
    address: usize,
    entries: Vec<MagicUndo>,
}
thread_local! {
    static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}

pub(crate) fn address(state: &MagicState) -> usize {
    std::ptr::from_ref(state).addr()
}

pub(crate) fn active(state: &MagicState) -> bool {
    CAPTURE.with(|capture| {
        capture
            .borrow()
            .as_ref()
            .is_some_and(|c| c.address == address(state))
    })
}

pub(super) fn retain(entries: Vec<MagicUndo>) {
    CAPTURE.with(|capture| {
        capture
            .borrow_mut()
            .as_mut()
            .expect("active capture")
            .entries
            .extend(entries);
    });
}

pub(crate) struct Rewind(Vec<MagicUndo>);

impl Rewind {
    pub(crate) fn apply(mut self, state: &mut MagicState) {
        while let Some(entry) = self.0.pop() {
            entry.undo(state);
        }
    }
}

struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        CAPTURE.with(|capture| *capture.borrow_mut() = None);
    }
}

pub(crate) fn capture<T>(address: usize, run: impl FnOnce() -> T) -> (T, Rewind) {
    CAPTURE.with(|capture| {
        assert!(capture.borrow().is_none(), "nested journal experiment");
        *capture.borrow_mut() = Some(Capture {
            address,
            entries: Vec::new(),
        });
    });
    let guard = Guard;
    let result = run();
    let entries =
        CAPTURE.with(|capture| capture.borrow_mut().take().expect("active capture").entries);
    drop(guard);
    (result, Rewind(entries))
}

pub(crate) fn replay(state: &mut MagicState, batches: &[crate::state::CommittedBatch]) -> Rewind {
    let ((), rewind) = capture(address(state), || {
        for batch in batches {
            let mut transaction =
                super::EventTransaction::new_disposable(state, batch.events.len() * 3 + 1);
            for event in &batch.events {
                transaction.stage(event).expect("experiment redo event");
            }
            transaction.commit().expect("experiment redo commit");
        }
    });
    rewind
}
