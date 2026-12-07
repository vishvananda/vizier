//! Borrow the production query implementation over a reducer-staged state.

use super::MagicEngine;
use crate::state::MagicState;

impl MagicEngine {
    pub(super) fn query_staged_state<T>(
        &mut self,
        state: MagicState,
        query: impl FnOnce(&MagicEngine) -> T,
    ) -> T {
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_staged_query();
        let original = std::mem::replace(&mut self.state, state);
        crate::state::forget_derived(&self.state);
        let guard = QueryStateGuard {
            engine: self,
            original,
            original_cursor: None,
            restore_cursor: false,
        };
        query(guard.engine)
    }

    pub(super) fn query_staged_state_with_cursor<T>(
        &mut self,
        state: MagicState,
        cursor: Option<super::in_flight::InFlightAction>,
        query: impl FnOnce(&MagicEngine) -> T,
    ) -> T {
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_staged_query();
        let original = std::mem::replace(&mut self.state, state);
        crate::state::forget_derived(&self.state);
        let original_cursor = std::mem::replace(&mut self.in_flight, cursor);
        let guard = QueryStateGuard {
            engine: self,
            original,
            original_cursor,
            restore_cursor: true,
        };
        query(guard.engine)
    }
}

struct QueryStateGuard<'a> {
    engine: &'a mut MagicEngine,
    original: MagicState,
    original_cursor: Option<super::in_flight::InFlightAction>,
    restore_cursor: bool,
}

impl Drop for QueryStateGuard<'_> {
    fn drop(&mut self) {
        std::mem::swap(&mut self.engine.state, &mut self.original);
        crate::state::forget_derived(&self.engine.state);
        if self.restore_cursor {
            std::mem::swap(&mut self.engine.in_flight, &mut self.original_cursor);
        }
    }
}
