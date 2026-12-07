//! Game-neutral contract for moving, rather than copying, counters.
use vizier_engine::counter_move::{CounterMoveHooks, move_counters};
struct Hooks {
    available: bool,
    donor: i64,
    recipient: i64,
    prevent_removal: bool,
}
impl CounterMoveHooks for Hooks {
    type Error = ();
    fn subjects_available(&self) -> bool {
        self.available
    }
    fn available_counters(&self) -> i64 {
        self.donor
    }
    fn remove(&mut self, amount: i64) -> Result<i64, ()> {
        let removed = if self.prevent_removal { 0 } else { amount };
        self.donor -= removed;
        Ok(removed)
    }
    fn place(&mut self, amount: i64) -> Result<(), ()> {
        self.recipient += amount;
        Ok(())
    }
}
pub(crate) fn move_requires_both_subjects_and_actual_removal() {
    for available in [false, true] {
        for donor in [0, 1, 3] {
            for prevent_removal in [false, true] {
                let mut hooks = Hooks {
                    available,
                    donor,
                    recipient: 2,
                    prevent_removal,
                };
                move_counters(&mut hooks, 1).unwrap();
                let moved = i64::from(available && donor > 0 && !prevent_removal);
                assert_eq!((hooks.donor, hooks.recipient), (donor - moved, 2 + moved));
            }
        }
    }
}
