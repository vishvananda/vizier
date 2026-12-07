//! Minimum-valued identity selection contract, independent of game vocabulary.
use vizier_engine::query_aggregate::minimum_keys;

/// Check empty scans, all ties, late minima, stable identity ordering and
/// integer extremes without arithmetic overflow.
///
/// # Panics
/// Panics if minimum selection loses a tied identity or includes a larger value.
pub fn check_minimum_keys() {
    check_largest_group();
    assert!(minimum_keys::<u32, i64>([]).is_empty());
    for (values, expected) in [
        ([(1, 4), (2, 2), (3, 2)], vec![2, 3]),
        ([(1, -2), (2, -3), (3, 0)], vec![2]),
        ([(3, 1), (2, 1), (1, 1)], vec![1, 2, 3]),
        ([(1, i64::MAX), (2, i64::MIN), (3, i64::MIN)], vec![2, 3]),
        ([(1, 7), (2, 7), (3, 6)], vec![3]),
    ] {
        assert_eq!(minimum_keys(values), expected);
        assert_eq!(minimum_keys(values.into_iter().rev()), expected);
    }
    assert_eq!(
        minimum_keys([("b", "low"), ("a", "low"), ("c", "upper")]),
        ["a", "b"]
    );
}

fn check_largest_group() {
    use vizier_engine::query_aggregate::{Error, largest_group};
    assert_eq!(largest_group::<_, u8, ()>([], None, Ok), Ok(0));
    for (keys, expected) in [
        ([Some(1), Some(2), Some(1), None], 2),
        ([Some(1), Some(2), Some(3), None], 1),
        ([None, None, None, None], 0),
    ] {
        assert_eq!(largest_group(keys, Some(4), Ok::<_, ()>), Ok(expected));
        assert_eq!(
            largest_group(keys.into_iter().rev(), None, Ok::<_, ()>),
            Ok(expected)
        );
    }
    assert_eq!(
        largest_group([0, 1], Some(1), |_| -> Result<Option<u8>, ()> {
            panic!("bound precedes qualification")
        }),
        Err(Error::CollectionBound)
    );
    let mut visited = Vec::new();
    assert_eq!(
        largest_group([1, 2, 3], None, |value| {
            visited.push(value);
            if value == 2 {
                Err("query")
            } else {
                Ok(Some(value))
            }
        }),
        Err(Error::Query("query"))
    );
    assert_eq!(visited, [1, 2]);
}
