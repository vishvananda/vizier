//! Release disposable search history and reuse bounded empty staging capacity.
use std::cell::{Cell, RefCell};

use super::{ExecutionMode, MagicEngine};
use crate::state::CommittedEvent;

const MAX_EVENT_CAPACITY: usize = 32;

thread_local! {
    // This owns no live events and adds no storage to engines or search nodes.
    // Taking the vector releases the borrow before any engine work begins.
    static EVENT_BUFFER: RefCell<Vec<CommittedEvent>> = const { RefCell::new(Vec::new()) };
    static SUPPRESS_SEARCH_EVENTS: Cell<u32> = const { Cell::new(0) };
}

/// RAII guard for hypothetical search transitions whose committed events are
/// immediately discarded after the command completes. Settled fast paths use
/// this to apply state mutations in place without allocating `CommittedEvent`s
/// or `Vec<HistoryFact>` deltas.
pub(in crate::game) struct SuppressSearchEvents;

impl SuppressSearchEvents {
    #[inline]
    pub(in crate::game) fn enter() -> Self {
        SUPPRESS_SEARCH_EVENTS.with(|depth| depth.set(depth.get() + 1));
        Self
    }
}

impl Drop for SuppressSearchEvents {
    #[inline]
    fn drop(&mut self) {
        SUPPRESS_SEARCH_EVENTS.with(|depth| depth.set(depth.get() - 1));
    }
}

#[inline]
pub(in crate::game) fn suppressing_search_events() -> bool {
    SUPPRESS_SEARCH_EVENTS.with(Cell::get) > 0
}

pub(super) fn take_event_buffer(mode: ExecutionMode) -> Vec<CommittedEvent> {
    if mode == ExecutionMode::Search {
        EVENT_BUFFER.take()
    } else {
        Vec::new()
    }
}

fn recycle_events(mut events: Vec<CommittedEvent>) {
    if events.capacity() > MAX_EVENT_CAPACITY {
        return;
    }
    events.clear();
    EVENT_BUFFER.with_borrow_mut(|buffer| {
        if events.capacity() > buffer.capacity() {
            *buffer = events;
        }
    });
}

impl MagicEngine {
    pub(super) fn discard_search_history(&mut self) {
        if self.execution_mode == ExecutionMode::Search
            && let Some(batch) = self.batches.pop()
        {
            recycle_events(batch.events);
        }
        self.batches.clear();
        if self.in_flight.is_none() {
            // Removing the sole receipt preserves BTreeMap's empty root for
            // the next command. Cloning an empty map still allocates nothing.
            // Larger inherited histories use the ordinary linear clear path.
            if self.idempotency.len() <= 1 {
                let _ = self.idempotency.pop_first();
            } else {
                self.idempotency.clear();
            }
        }
    }
}

#[cfg(test)]
#[path = "search_history_tests.rs"]
mod tests;
