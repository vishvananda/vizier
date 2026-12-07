use super::*;

#[test]
fn dependencies_override_timestamps_but_never_cross_layers() {
    // id, layer, timestamp
    let values = vec![(1, 1, 30), (2, 1, 10), (3, 0, 50), (4, 1, 20)];
    let ordered = order_with_cycle_fallback(
        values,
        |v| v.1,
        |v| (v.2, v.0),
        |a, b| matches!((a.0, b.0), (2, 1) | (4, 2) | (3, 4)),
    );
    assert_eq!(
        ordered.iter().map(|v| v.0).collect::<Vec<_>>(),
        [3, 1, 2, 4]
    );
}

#[test]
fn cycles_fall_back_after_ready_items_without_losing_occurrences() {
    let ordered = order_with_cycle_fallback(
        vec![2, 3, 1],
        |_| 0,
        |v| *v,
        |a, b| matches!((*a, *b), (1, 2) | (2, 1)),
    );
    assert_eq!(ordered, [3, 1, 2]);
    // A self dependency is ignored, and equal keys retain occurrence order.
    let ordered = order_with_cycle_fallback(vec![7, 4, 8], |_| 0, |_| 0, |a, b| a == b);
    assert_eq!(ordered, [7, 4, 8]);
    assert!(order_with_cycle_fallback(Vec::<u8>::new(), |_| 0, |_| 0, |_, _| false).is_empty());
}

#[test]
fn dependency_intersections_handle_empty_repeated_and_disjoint_keys() {
    assert!(!sorted_intersects::<u8>(&[], &[1]));
    assert!(!sorted_intersects(&[1, 3], &[2, 4]));
    assert!(sorted_intersects(&[1, 2, 2, 9], &[2, 2, 4]));
    assert!(sorted_intersects(&[1, 5], &[2, 5]));
}
