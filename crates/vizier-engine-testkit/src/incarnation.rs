pub(crate) fn immediate_successor_rejects_later_and_ambiguous_incarnations() {
    let prior = |object| match object {
        2 | 4 => Some(1),
        3 => Some(2),
        _ => None,
    };
    assert_eq!(
        vizier_engine::incarnation::immediate_successor(1, [2, 3], prior),
        Some(2)
    );
    assert_eq!(
        vizier_engine::incarnation::immediate_successor(1, [3], prior),
        None
    );
    assert_eq!(
        vizier_engine::incarnation::immediate_successor(1, [2, 4], prior),
        None
    );
    assert_eq!(
        vizier_engine::incarnation::immediate_successor(1, [], prior),
        None
    );
}
