use crate::counter::{CounterBag, apply_registered_deltas, apply_scaled_delta};
use crate::ids::CounterKindId;
use vizier_core::CheckedI64;

fn n(value: i64) -> CheckedI64 {
    CheckedI64::new(value)
}

#[test]
fn registrations_follow_bag_order_and_ignore_unregistered_kinds() {
    let bag = CounterBag::from([
        (CounterKindId(7), n(3)),
        (CounterKindId(2), n(4)),
        (CounterKindId(5), n(100)),
    ]);
    let mut visited = Vec::new();
    let mut values = [Some(n(2)), None, Some(n(8))];
    assert_eq!(
        apply_registered_deltas(&bag, &mut values, |kind| {
            visited.push(kind.0);
            match kind.0 {
                2 => Some([n(-1), n(1), n(-1)]),
                7 => Some([n(2), n(-1), n(0)]),
                _ => None,
            }
        }),
        Some(())
    );
    assert_eq!(visited, vec![2, 5, 7]);
    assert_eq!(values, [Some(n(4)), None, Some(n(4))]);
}
#[test]
fn every_product_is_checked_before_any_characteristic_changes() {
    for absent in [false, true] {
        let mut values = [Some(n(2)), (!absent).then_some(n(3))];
        let before = values;
        assert_eq!(
            apply_scaled_delta(&mut values, [n(1), n(i64::MAX)], n(2)),
            None
        );
        assert_eq!(values, before);
    }
}
#[test]
fn addition_overflow_preserves_earlier_component_updates_and_stops_later_rows() {
    let bag = CounterBag::from([(CounterKindId(1), n(1)), (CounterKindId(2), n(1))]);
    let mut values = [Some(n(0)), Some(n(i64::MAX))];
    let mut visited = Vec::new();
    assert_eq!(
        apply_registered_deltas(&bag, &mut values, |kind| {
            visited.push(kind);
            Some([n(2), n(1)])
        }),
        None
    );
    assert_eq!(values, [Some(n(2)), Some(n(i64::MAX))]);
    assert_eq!(visited, vec![CounterKindId(1)]);
}
#[test]
fn signed_scaling_keeps_unclamped_values_and_zero_deltas() {
    let mut values = [Some(n(0)), Some(n(i64::MIN))];
    assert_eq!(
        apply_scaled_delta(&mut values, [n(-3), n(0)], n(5)),
        Some(())
    );
    assert_eq!(values, [Some(n(-15)), Some(n(i64::MIN))]);
    let before = values;
    assert_eq!(
        apply_scaled_delta(&mut values, [n(i64::MIN), n(i64::MAX)], n(0)),
        Some(())
    );
    assert_eq!(values, before);
}
