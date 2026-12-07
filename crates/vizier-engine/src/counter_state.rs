//! A counter may replace one direction of a boolean state transition.
use vizier_core::CheckedI64;

/// The adapter supplies the effective state and counter total, including
/// earlier instructions in the same transaction.
pub trait CounterStateAccess {
    fn current_state(&self) -> bool;
    fn counter_count(&self) -> CheckedI64;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterStateChange {
    Unchanged,
    State(bool),
    Counter {
        before: CheckedI64,
        after: CheckedI64,
    },
}

/// Plan a transition, consuming one counter instead when changing to the
/// protected value. No transition means no counter consumption. The caller
/// commits the returned change through its ordinary event reducer.
#[must_use]
pub fn plan(
    access: &impl CounterStateAccess,
    requested: bool,
    protected: bool,
) -> CounterStateChange {
    if access.current_state() == requested {
        return CounterStateChange::Unchanged;
    }
    let before = access.counter_count();
    if requested == protected && before.get() > 0 {
        CounterStateChange::Counter {
            before,
            after: CheckedI64::new(before.get() - 1),
        }
    } else {
        CounterStateChange::State(requested)
    }
}
