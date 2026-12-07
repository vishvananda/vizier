use std::cell::RefCell;
use vizier_engine::creation_batch::{CreationBatchHooks, plan};
struct Hooks {
    allocated: RefCell<Vec<usize>>,
    fail_at: Option<usize>,
}
impl CreationBatchHooks for Hooks {
    type Identity = usize;
    type Event = usize;
    type Error = ();
    fn identities(&self, total: usize) -> Result<Vec<usize>, ()> {
        if total > 8 {
            Err(())
        } else {
            Ok((0..total).collect())
        }
    }
    fn create(&self, id: usize) -> Result<usize, ()> {
        self.allocated.borrow_mut().push(id);
        if self.fail_at == Some(id) {
            Err(())
        } else {
            Ok(id)
        }
    }
    fn capacity_error(&self) {}
}
pub(crate) fn reservations_distinguish_simultaneous_creations_and_refuse_capacity() {
    let hooks = Hooks {
        allocated: RefCell::new(Vec::new()),
        fail_at: None,
    };
    assert_eq!(plan(&hooks, 2, 3), Ok(vec![2, 3, 4]));
    hooks.allocated.borrow_mut().clear();
    assert_eq!(plan(&hooks, 7, 2), Err(()));
    assert!(hooks.allocated.borrow().is_empty());
    assert_eq!(plan(&hooks, usize::MAX, 1), Err(()));
    assert_eq!(plan(&hooks, usize::MAX, 0), Ok(vec![]));
}
pub(crate) fn failing_creation_cannot_publish_a_partial_batch() {
    let hooks = Hooks {
        allocated: RefCell::new(Vec::new()),
        fail_at: Some(1),
    };
    assert_eq!(plan(&hooks, 0, 3), Err(()));
    assert_eq!(*hooks.allocated.borrow(), vec![0, 1]);
}

pub(crate) fn delayed_followup_retains_exact_creation_batch_and_is_atomic() {
    use vizier_engine::creation_batch::{CreationFollowupHooks, with_followup};
    #[derive(Debug, PartialEq, Eq)]
    enum Event {
        Created(usize),
        Other,
        Delayed(Vec<usize>),
    }
    struct Followup(bool);
    impl CreationFollowupHooks for Followup {
        type Identity = usize;
        type Event = Event;
        type Error = ();
        fn created_identity(&self, event: &Event) -> Option<usize> {
            match event {
                Event::Created(id) => Some(*id),
                _ => None,
            }
        }
        fn followup(&mut self, ids: Vec<usize>) -> Result<Event, ()> {
            if self.0 {
                Err(())
            } else {
                Ok(Event::Delayed(ids))
            }
        }
    }
    let first = with_followup(
        &mut Followup(false),
        vec![Event::Created(4), Event::Other, Event::Created(5)],
    )
    .unwrap();
    assert_eq!(first.last(), Some(&Event::Delayed(vec![4, 5])));
    let second = with_followup(&mut Followup(false), vec![Event::Created(6)]).unwrap();
    assert_eq!(second.last(), Some(&Event::Delayed(vec![6])));
    assert_eq!(
        with_followup(&mut Followup(true), vec![Event::Created(7)]),
        Err(())
    );
}
