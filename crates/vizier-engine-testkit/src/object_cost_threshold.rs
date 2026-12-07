//! Threshold-payment contracts, independent of either game's vocabulary.
use vizier_engine::object_cost_threshold::{ThresholdRules, selected_total};

struct Rules;

impl ThresholdRules for Rules {
    type Choice = (u8, Option<i64>);
    type Object = u8;

    fn contribution(&self, choice: &Self::Choice) -> Option<(u8, i64)> {
        Some((choice.0, choice.1?))
    }
}

/// # Panics
/// Panics if a rejected group receives a total, signed contributions are lost,
/// or empty and distinct selections are not summed exactly.
pub fn check_selected_total() {
    assert_eq!(selected_total(&Rules, &[]), Some(0));
    assert_eq!(
        selected_total(&Rules, &[(1, Some(1)), (2, Some(2))]),
        Some(3)
    );
    assert_eq!(
        selected_total(&Rules, &[(1, Some(4)), (2, Some(-2))]),
        Some(2)
    );
    assert_eq!(selected_total(&Rules, &[(1, Some(3)), (1, Some(3))]), None);
    assert_eq!(selected_total(&Rules, &[(1, None)]), None);
    assert_eq!(
        selected_total(&Rules, &[(1, Some(i64::MAX)), (2, Some(1))]),
        None
    );
}
