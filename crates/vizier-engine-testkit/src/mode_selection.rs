//! Contract coverage for ordered alternatives with and without repetition.
use vizier_engine::mode_selection::SelectionPolicy;

pub(crate) fn repeated_selections_preserve_cardinality_membership_and_exact_prefixes() {
    let policy = SelectionPolicy {
        minimum: 3,
        maximum: 3,
        allow_repetition: true,
    };
    let domain = [7, 3, 9];
    assert!(policy.accepts(&domain, &[7, 7, 7]));
    assert!(policy.accepts(&domain, &[3, 7, 3]));
    assert!(!policy.accepts(&domain, &[7, 7]));
    assert!(!policy.accepts(&domain, &[7, 7, 7, 7]));
    assert!(!policy.accepts(&domain, &[7, 7, 2]));
    let (answers, complete) = policy.enumerate(&domain, 10).unwrap();
    assert!(complete);
    assert_eq!(
        answers,
        vec![
            vec![7, 7, 7],
            vec![7, 7, 3],
            vec![7, 7, 9],
            vec![7, 3, 3],
            vec![7, 3, 9],
            vec![7, 9, 9],
            vec![3, 3, 3],
            vec![3, 3, 9],
            vec![3, 9, 9],
            vec![9, 9, 9],
        ]
    );
    for limit in 0..10 {
        let (prefix, complete) = policy.enumerate(&domain, limit).unwrap();
        assert!(!complete);
        assert_eq!(prefix, answers[..limit]);
    }
    let distinct = SelectionPolicy {
        allow_repetition: false,
        ..policy
    };
    assert!(!distinct.accepts(&domain, &[7, 7, 7]));
    assert_eq!(
        distinct.enumerate(&domain, 1).unwrap(),
        (vec![vec![7, 3, 9]], true)
    );
    assert_eq!(
        policy.enumerate(&[7], 1).unwrap(),
        (vec![vec![7, 7, 7]], true)
    );
}

pub(crate) fn empty_and_invalid_domains_do_not_fabricate_choices() {
    for allow_repetition in [false, true] {
        let policy = SelectionPolicy {
            minimum: 0,
            maximum: 3,
            allow_repetition,
        };
        assert_eq!(
            policy.enumerate::<u8>(&[], 1).unwrap(),
            (vec![vec![]], true)
        );
        assert!(policy.enumerate(&[1, 1], 9).is_err());
        assert!(
            SelectionPolicy {
                minimum: 4,
                ..policy
            }
            .enumerate(&[1], 9)
            .is_err()
        );
        assert_eq!(
            SelectionPolicy {
                minimum: 1,
                ..policy
            }
            .enumerate::<u8>(&[], 0)
            .unwrap(),
            (vec![], true)
        );
    }
}
