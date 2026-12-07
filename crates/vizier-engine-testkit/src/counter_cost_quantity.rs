//! Numeric and repeated-choice payments share one exact counter-cost procedure.
use std::collections::BTreeMap;
use vizier_engine::counter_cost::{CounterCostRules, plan, plan_quantities};
struct Rules(BTreeMap<u8, u64>);
impl CounterCostRules for Rules {
    type Choice = u8;
    type Object = u8;
    fn available(&self, choice: &u8) -> Option<(u8, u64)> {
        Some((*choice, *self.0.get(choice)?))
    }
}
pub(crate) fn quantities_share_exact_payment_and_refuse_stale_overdraw_and_overflow() {
    let rules = Rules(BTreeMap::from([(1, 3), (2, u64::MAX)]));
    assert_eq!(plan_quantities(&rules, [(&1, 3)], 3, 3), Some(vec![(1, 3)]));
    assert_eq!(plan(&rules, &[1, 1, 1], 3, 3), Some(vec![(1, 3)]));
    assert_eq!(plan_quantities(&rules, [(&1, 0)], 0, 0), Some(vec![]));
    assert_eq!(plan_quantities(&rules, [(&9, 0)], 0, 0), None);
    assert_eq!(plan_quantities(&rules, [(&1, 4)], 4, 4), None);
    assert_eq!(plan_quantities(&rules, [(&1, 2), (&1, 2)], 4, 4), None);
    assert_eq!(plan_quantities(&rules, [(&1, 2)], 3, 3), None);
    assert_eq!(plan_quantities(&rules, [(&1, 2)], 0, 1), None);
    assert_eq!(
        plan_quantities(&rules, [(&2, u64::MAX), (&2, 1)], 0, u64::MAX),
        None
    );
    assert_eq!(
        plan_quantities(&rules, [(&2, u64::MAX)], u64::MAX, u64::MAX),
        Some(vec![(2, u64::MAX)])
    );
}
