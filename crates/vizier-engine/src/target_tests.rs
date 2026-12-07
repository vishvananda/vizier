use crate::target::{SelectionLimits, validate_selection};

const LIMITS: SelectionLimits = SelectionLimits {
    minimum: 1,
    maximum: 2,
    allow_repeated: false,
};

#[test]
fn shape_refusal_precedes_live_queries() {
    for targets in [vec![], vec![1, 2, 3], vec![1, 1]] {
        assert_eq!(
            validate_selection(&targets, LIMITS, |_| -> Result<bool, ()> {
                panic!("malformed selections cannot query live state")
            }),
            Ok(false)
        );
    }
    assert_eq!(
        validate_selection(
            &[1],
            SelectionLimits {
                minimum: 2,
                maximum: 1,
                ..LIMITS
            },
            |_| Ok::<_, ()>(true)
        ),
        Ok(false)
    );
}

#[test]
fn repetition_is_per_occurrence_and_can_be_permitted() {
    for targets in [&[1][..], &[1, 2][..], &[1][..]] {
        assert_eq!(
            validate_selection(targets, LIMITS, |_| Ok::<_, ()>(true)),
            Ok(true)
        );
    }
    assert_eq!(
        validate_selection(
            &[1, 1],
            SelectionLimits {
                allow_repeated: true,
                ..LIMITS
            },
            |_| Ok::<_, ()>(true)
        ),
        Ok(true)
    );
}

#[test]
fn optional_empty_selections_do_not_query_state() {
    for maximum in [0, 2] {
        assert_eq!(
            validate_selection::<u8, ()>(
                &[],
                SelectionLimits {
                    minimum: 0,
                    maximum,
                    ..LIMITS
                },
                |_| panic!("no target")
            ),
            Ok(true)
        );
    }
    assert_eq!(
        validate_selection(
            &[1],
            SelectionLimits {
                minimum: 0,
                maximum: 0,
                ..LIMITS
            },
            |_| Ok::<_, ()>(true)
        ),
        Ok(false)
    );
}

#[test]
fn live_queries_preserve_order_and_distinguish_faults() {
    let mut seen = Vec::new();
    assert_eq!(
        validate_selection(&[3, 1], LIMITS, |target| {
            seen.push(*target);
            Ok::<_, &str>(*target != 1)
        }),
        Ok(false)
    );
    assert_eq!(seen, [3, 1]);
    assert_eq!(
        validate_selection(&[3, 1], LIMITS, |_| Err("query failed")),
        Err("query failed")
    );
    // The game chooses identity semantics, including generational references.
    assert_eq!(
        validate_selection(&[(7, 1), (7, 2)], LIMITS, |target| Ok::<_, ()>(
            *target == (7, 2)
        )),
        Ok(false)
    );
}

#[test]
fn resolution_stops_only_for_a_nonempty_entirely_illegal_selection() {
    for (selected, expected) in [
        (vec![], false),
        (vec![false], true),
        (vec![false, false], true),
        (vec![false, true], false),
        (vec![true, false], false),
        (vec![true, true], false),
    ] {
        assert_eq!(
            super::target::all_illegal(selected, Ok::<_, ()>),
            Ok(expected)
        );
    }
}

#[test]
fn resolution_preserves_occurrence_context_and_short_circuits() {
    let mut queried = Vec::new();
    let selected = [(1, 7), (2, 7), (3, 8)];
    assert_eq!(
        super::target::all_illegal(selected, |(restriction, target)| {
            queried.push((restriction, target));
            // The same object is illegal for one occurrence and legal for another.
            assert_ne!(restriction, 3, "later queries are not needed");
            Ok::<_, ()>(restriction == 2)
        }),
        Ok(false)
    );
    assert_eq!(queried, [(1, 7), (2, 7)]);
}

#[test]
fn resolution_query_faults_are_not_illegal_targets() {
    assert_eq!(
        super::target::all_illegal([1, 2], |target| {
            if target == 1 {
                Ok(false)
            } else {
                Err("query failed")
            }
        }),
        Err("query failed")
    );
    assert_eq!(
        super::target::all_illegal(std::iter::empty::<u8>(), |_| -> Result<bool, ()> {
            panic!("no selected target")
        }),
        Ok(false)
    );
}
