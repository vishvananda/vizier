use super::{Error, Reduction, integer};

#[test]
fn qualification_preserves_order_and_empty_aggregate_values() {
    assert_eq!(super::minimum_keys([(3, 2), (1, 4), (2, 2)]), [2, 3]);
    for (reduction, expected) in [
        (Reduction::Sum, 4),
        (Reduction::Maximum { floor: 0 }, 7),
        (Reduction::Maximum { floor: 10 }, 10),
    ] {
        let mut visited = Vec::new();
        assert_eq!(
            integer([Some(-3), None, Some(7)], Some(3), reduction, |item| {
                visited.push(item);
                Ok::<_, ()>(item)
            }),
            Ok(expected)
        );
        assert_eq!(visited, [Some(-3), None, Some(7)]);
    }
    for (reduction, expected) in [(Reduction::Sum, 0), (Reduction::Maximum { floor: -8 }, -8)] {
        assert_eq!(
            integer([], Some(0), reduction, |(): ()| -> Result<_, ()> {
                panic!("empty collection")
            }),
            Ok(expected)
        );
        assert_eq!(
            integer([()], None, reduction, |()| Ok::<_, ()>(None)),
            Ok(expected)
        );
    }
}

#[test]
fn collection_bound_precedes_qualification_including_excluded_items() {
    assert_eq!(
        integer([0, 1], Some(1), Reduction::Sum, |_| -> Result<_, ()> {
            panic!("oversized collection must not be queried")
        }),
        Err(Error::CollectionBound)
    );
    assert_eq!(
        integer([0, 1], Some(2), Reduction::Sum, |item| {
            Ok::<_, ()>((item == 1).then_some(1))
        }),
        Ok(1)
    );
}

#[test]
fn query_failure_and_overflow_stop_before_later_items() {
    for values in [[i64::MAX, 1, -1], [i64::MIN, -1, 1]] {
        let mut visited = 0;
        assert_eq!(
            integer(values, None, Reduction::Sum, |value| {
                visited += 1;
                Ok::<_, ()>(Some(value))
            }),
            Err(Error::Overflow)
        );
        assert_eq!(visited, 2);
    }
    let mut visited = Vec::new();
    assert_eq!(
        integer([1, 2, 3], None, Reduction::Sum, |item| {
            visited.push(item);
            if item == 2 { Err("query") } else { Ok(Some(1)) }
        }),
        Err(Error::Query("query"))
    );
    assert_eq!(visited, [1, 2]);
}

#[test]
fn slices_charge_excluded_items_and_resume_after_the_last_visited_key() {
    use super::advance;
    let price = std::num::NonZeroU64::new(2).unwrap();
    let source = [(2, Some(5)), (7, None), (9, Some(-3))];
    for initial_credit in 0..=7 {
        let mut credit = initial_credit;
        let mut calls = 0;
        let progress = advance(source, Reduction::Sum, 0, &mut credit, price, |value| {
            calls += 1;
            Ok::<_, ()>(value)
        })
        .unwrap();
        let visited = (initial_credit / 2).min(3);
        assert_eq!(progress.consumed, visited);
        assert_eq!(calls, visited);
        assert_eq!(credit, initial_credit - visited * 2);
        assert_eq!(progress.complete, visited == 3);
        let start = usize::try_from(visited).unwrap();
        assert_eq!(progress.last, start.checked_sub(1).map(|i| source[i].0));
        let resumed = advance(
            source[start..].iter().copied(),
            Reduction::Sum,
            progress.value,
            &mut 20,
            price,
            Ok::<_, ()>,
        )
        .unwrap();
        assert!(resumed.complete);
        assert_eq!(resumed.value, 2);
    }
    let empty = advance(
        [],
        Reduction::Sum,
        12,
        &mut 0,
        price,
        |(): ()| -> Result<Option<i64>, ()> { panic!("empty") },
    )
    .unwrap();
    assert_eq!(
        empty,
        super::Progress::<u32> {
            value: 12,
            consumed: 0,
            last: None,
            complete: true
        }
    );
}

#[test]
fn sliced_query_errors_do_not_qualify_later_items() {
    for overflow in [false, true] {
        let mut visited = Vec::new();
        let mut credit = 10;
        let result = super::advance(
            [(1, i64::MAX), (2, 1), (3, 0)],
            Reduction::Sum,
            0,
            &mut credit,
            std::num::NonZeroU64::new(1).unwrap(),
            |value| {
                visited.push(value);
                if value == 1 && !overflow {
                    Err("query")
                } else {
                    Ok(Some(value))
                }
            },
        );
        assert_eq!(
            result,
            Err(if overflow {
                Error::Overflow
            } else {
                Error::Query("query")
            })
        );
        assert_eq!(visited, [i64::MAX, 1]);
        assert_eq!(credit, 8);
    }
}

#[test]
fn signed_aggregate_visits_each_item_once_at_every_board_size() {
    for size in [50, 200, 800] {
        let numbers: Vec<i64> = (1..=size).map(|i| -i64::from(i)).collect();
        for (reduction, expected) in [
            (Reduction::Sum, numbers.iter().sum()),
            (Reduction::Maximum { floor: i64::MIN }, -1),
            (Reduction::Minimum { ceiling: i64::MAX }, -i64::from(size)),
        ] {
            let mut reads = 0;
            let result = integer(&numbers, Some(numbers.len()), reduction, |n| {
                reads += 1;
                Ok::<_, ()>(Some(*n))
            });
            assert_eq!(result, Ok(expected));
            assert_eq!(reads, numbers.len());
        }
    }
}

#[test]
fn distinct_aggregate_reads_each_candidate_once_at_every_board_size() {
    for size in [50, 200, 800] {
        for distinct in [1, 7, size] {
            let mut reads = 0;
            let result = crate::query_distinct::count(0..size, Some(size), |index| {
                reads += 1;
                Ok::<_, ()>(Some(index % distinct))
            });
            assert_eq!(result, Ok(i64::try_from(distinct).unwrap()));
            assert_eq!(reads, size);
        }
    }
}
