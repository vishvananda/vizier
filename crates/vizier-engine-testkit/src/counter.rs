//! Ordered counter-change contract shared by game adapters.
use vizier_core::CheckedI64;
use vizier_engine::counter::plan_change_after;

/// Checks that each instruction observes pending totals, saturates removals,
/// preserves separate events, and refuses overflow after pending additions.
///
/// # Panics
/// Panics when the shared counter planner violates the contract.
pub fn check_ordered_changes() {
    let current = CheckedI64::new(3);
    let mut pending = Vec::new();
    let mut changes = Vec::new();
    for amount in [1, 1, -8, -1, 2, 0] {
        if let Some((before, after)) =
            plan_change_after(current, amount.into(), pending.iter().copied()).unwrap()
        {
            changes.push((before.get(), after.get()));
            pending.push(after);
        }
    }
    assert_eq!(changes, [(3, 4), (4, 5), (5, 0), (0, 2)]);
    assert!(plan_change_after(current, 1.into(), [i64::MAX.into()].into_iter()).is_err());
    assert_eq!(
        plan_change_after(current, i64::MIN.into(), std::iter::empty()).unwrap(),
        Some((current, 0.into()))
    );
}
