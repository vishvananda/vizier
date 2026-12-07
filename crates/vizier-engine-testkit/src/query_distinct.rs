//! Contract for distinct aggregation, independent of game vocabulary.
/// Verify qualification, deduplication, admission bounds and query failures.
///
/// # Panics
/// Panics when distinct aggregation violates any of these shared contracts.
pub fn qualified_values_are_distinct_and_failures_are_preserved() {
    use vizier_engine::{
        query_distinct::{count, count_all},
        query_scan::Error,
    };
    assert_eq!(
        count(
            [Some(-1), Some(0), Some(0), None, Some(2)],
            None,
            Ok::<_, ()>
        ),
        Ok(3)
    );
    assert_eq!(count([None::<i64>; 3], None, Ok::<_, ()>), Ok(0));
    let mut calls = 0;
    assert_eq!(
        count([1, 2], Some(1), |value| {
            calls += 1;
            Ok::<_, ()>(Some(value))
        }),
        Err(Error::CollectionBound)
    );
    assert_eq!(calls, 0);
    assert_eq!(
        count([1, 2, 3], None, |value| {
            calls += 1;
            if value == 2 {
                Err("query")
            } else {
                Ok(Some(value))
            }
        }),
        Err(Error::Query("query"))
    );
    assert_eq!(calls, 2);
    assert_eq!(
        count_all(
            [Some(vec![1, 2]), None, Some(vec![2, 3]), Some(vec![])],
            None,
            Ok::<_, ()>
        ),
        Ok(3)
    );
    assert_eq!(count_all([None::<Vec<u8>>; 0], None, Ok::<_, ()>), Ok(0));
    let mut qualified = 0;
    assert_eq!(
        count_all([1, 2], Some(1), |item| {
            qualified += 1;
            Ok::<_, ()>(Some([item]))
        }),
        Err(Error::CollectionBound)
    );
    assert_eq!(qualified, 0);
    assert_eq!(
        count_all([1, 2, 3], None, |item| {
            qualified += 1;
            if item == 2 {
                Err("query")
            } else {
                Ok(Some([item]))
            }
        }),
        Err(Error::Query("query"))
    );
    assert_eq!(qualified, 2);
}
