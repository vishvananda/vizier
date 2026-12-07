//! Contract for distributed counter payment, independent of any game's counters.
use vizier_engine::counter_cost::{CounterCostRules, candidates, capacity, plan};

struct Rules;
impl CounterCostRules for Rules {
    type Choice = u8;
    type Object = u8;

    fn available(&self, choice: &u8) -> Option<(u8, u64)> {
        match choice {
            1 => Some((1, 2)),
            2 => Some((2, 1)),
            3 => Some((3, 0)),
            5 => Some((5, 70_000)),
            _ => None,
        }
    }
}

pub(crate) fn counter_payment_is_exact_across_objects_and_never_saturates() {
    crate::counter_cost_quantity::quantities_share_exact_payment_and_refuse_stale_overdraw_and_overflow();
    assert_eq!(candidates(&Rules, &[1, 2, 3, 4, 1], &[1]), vec![1, 2]);
    assert_eq!(candidates(&Rules, &[1, 2, 3, 4, 1], &[1, 1]), vec![2]);
    assert!(candidates(&Rules, &[1, 2], &[1, 1, 1]).is_empty());
    assert_eq!(capacity(&Rules, &[1, 2, 1, 3, 4], 100), Some(3));
    assert_eq!(capacity(&Rules, &[1, 2, 1, 3, 4], 2), Some(2));
    assert_eq!(capacity(&Rules, &[5, 1], 65_536), Some(65_536));
    assert_eq!(capacity(&Rules, &[1], -1), None);
    assert_eq!(plan(&Rules, &[2, 1, 1], 1, 8), Some(vec![(1, 2), (2, 1)]));
    assert_eq!(plan(&Rules, &[1], 1, 8), Some(vec![(1, 1)]));
    for choices in [&[][..], &[1, 1, 1], &[2, 2], &[3], &[4], &[1, 4]] {
        assert_eq!(plan(&Rules, choices, 1, 8), None, "{choices:?}");
    }
    assert_eq!(plan(&Rules, &[1, 2], 1, 1), None);
    assert_eq!(plan(&Rules, &[], 0, 8), Some(Vec::new()));
    assert_eq!(
        plan(&Rules, &vec![5; 65_536], 1, usize::MAX),
        Some(vec![(5, 65_536)])
    );
    assert_eq!(plan(&Rules, &vec![5; 70_001], 1, usize::MAX), None);
}
