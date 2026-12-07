use std::{cell::Cell, rc::Rc};

use super::{JournalError, Undo, UndoJournal};

struct Payload(Rc<Cell<u32>>);

impl Drop for Payload {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

struct Restore(Option<Box<Payload>>);

impl Undo<Option<Box<Payload>>> for Restore {
    fn undo(self, state: &mut Option<Box<Payload>>) {
        *state = self.0;
    }
}

fn take_payload(state: &mut Option<Box<Payload>>, (): ()) -> Restore {
    Restore(state.take())
}

#[test]
fn exchange_retains_nonclone_payload_until_commit() {
    let drops = Rc::new(Cell::new(0));
    let mut state = Some(Box::new(Payload(Rc::clone(&drops))));
    let mut journal = UndoJournal::new(&mut state, 1);
    journal
        .apply_exchange(|_| Ok::<_, ()>(()), take_payload)
        .unwrap();
    assert!(journal.state().is_none());
    assert_eq!(drops.get(), 0);
    journal.commit();
    assert!(state.is_none());
    assert_eq!(drops.get(), 1);
}

#[test]
fn failed_or_dropped_exchange_restores_original_allocation() {
    let drops = Rc::new(Cell::new(0));
    let mut state = Some(Box::new(Payload(Rc::clone(&drops))));
    let original = std::ptr::from_ref(state.as_deref().unwrap());
    for validate in [false, true] {
        let mut journal = UndoJournal::new(&mut state, 1);
        journal
            .apply_exchange(|_| Ok::<_, ()>(()), take_payload)
            .unwrap();
        if validate {
            assert_eq!(journal.validate(|_| Err(())), Err(JournalError::Domain(())));
        }
        drop(journal);
        assert_eq!(std::ptr::from_ref(state.as_deref().unwrap()), original);
        assert_eq!(drops.get(), 0);
    }
    drop(state);
    assert_eq!(drops.get(), 1);
}

#[test]
fn exchange_failure_precedes_mutation_and_rolls_back_prior_entries() {
    let drops = Rc::new(Cell::new(0));
    let mut state = Some(Box::new(Payload(Rc::clone(&drops))));
    let original = std::ptr::from_ref(state.as_deref().unwrap());
    for capacity in [0, 1, 2] {
        let mut journal = UndoJournal::new(&mut state, capacity);
        if capacity != 0 {
            journal
                .apply_exchange(|_| Ok::<_, ()>(()), take_payload)
                .unwrap();
        }
        let prepared = Cell::new(false);
        let result = journal.apply_exchange(
            |_| {
                prepared.set(true);
                Err::<(), _>(())
            },
            |_, ()| panic!("failed preparation or full journal must not exchange"),
        );
        assert_eq!(prepared.get(), capacity == 2);
        assert_eq!(
            result,
            Err(if capacity == 2 {
                JournalError::Domain(())
            } else {
                JournalError::CapacityExceeded
            })
        );
        assert_eq!(
            std::ptr::from_ref(journal.state().as_deref().unwrap()),
            original
        );
        assert_eq!(
            journal.apply_exchange(
                |_| panic!("aborted journal must not prepare"),
                |_, ()| panic!("aborted journal must not exchange"),
            ),
            Err::<(), JournalError<()>>(JournalError::Aborted)
        );
        drop(journal);
        assert_eq!(drops.get(), 0);
    }
}
