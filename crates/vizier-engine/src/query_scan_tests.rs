use super::{Error, advance, drain};
use std::{num::NonZeroU64, ops::ControlFlow};

#[test]
fn a_matching_item_completes_on_its_last_credit_without_reading_the_tail() {
    for matching in 0..3 {
        let mut inspected = Vec::new();
        let mut credit = u64::try_from(matching + 1).unwrap();
        let items = (0..4).map(|item| {
            assert!(item <= matching, "read past completed query");
            (item, item)
        });
        let progress = advance(
            items,
            false,
            &mut credit,
            NonZeroU64::new(1).unwrap(),
            |_, item| {
                inspected.push(item);
                Ok::<_, Error<()>>(if item == matching {
                    ControlFlow::Break(true)
                } else {
                    ControlFlow::Continue(false)
                })
            },
        )
        .unwrap();
        assert!(progress.complete && progress.value);
        assert_eq!(credit, 0);
        assert_eq!(progress.last, Some(matching));
        assert_eq!(progress.consumed, u64::try_from(matching + 1).unwrap());
        assert_eq!(inspected, (0..=matching).collect::<Vec<_>>());
    }
}

#[test]
fn draining_and_slicing_share_short_circuit_results_and_bound_refusal() {
    for matching in [None, Some(0), Some(1), Some(2)] {
        let predicate = |_, item| {
            Ok::<_, Error<()>>(if Some(item) == matching {
                ControlFlow::Break(true)
            } else {
                ControlFlow::Continue(false)
            })
        };
        let expected = drain([0, 1, 2], Some(3), false, predicate).unwrap();
        let mut offset = 0;
        loop {
            let progress = advance(
                (offset..3).map(|i| (i, i)),
                false,
                &mut 1,
                NonZeroU64::new(1).unwrap(),
                predicate,
            )
            .unwrap();
            if progress.complete {
                assert_eq!(progress.value, expected);
                break;
            }
            offset = progress.last.unwrap() + 1;
        }
    }
    let result = drain([0, 1], Some(1), false, |_, _| -> Result<_, Error<()>> {
        panic!("bound precedes qualification")
    });
    assert_eq!(result, Err(Error::CollectionBound));
}
