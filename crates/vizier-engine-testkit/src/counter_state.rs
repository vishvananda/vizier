use vizier_core::CheckedI64;
use vizier_engine::counter_state::{CounterStateAccess, CounterStateChange, plan};

struct Subject(bool, i64);
impl CounterStateAccess for Subject {
    fn current_state(&self) -> bool {
        self.0
    }
    fn counter_count(&self) -> CheckedI64 {
        self.1.into()
    }
}

pub(crate) fn counters_replace_only_actual_protected_transitions() {
    for protected in [false, true] {
        for count in [0, 1, 2, i64::MAX] {
            assert_eq!(
                plan(&Subject(protected, count), protected, protected),
                CounterStateChange::Unchanged
            );
            assert_eq!(
                plan(&Subject(protected, count), !protected, protected),
                CounterStateChange::State(!protected)
            );
            assert_eq!(
                plan(&Subject(!protected, count), protected, protected),
                if count == 0 {
                    CounterStateChange::State(protected)
                } else {
                    CounterStateChange::Counter {
                        before: count.into(),
                        after: (count - 1).into(),
                    }
                }
            );
        }
    }
}
