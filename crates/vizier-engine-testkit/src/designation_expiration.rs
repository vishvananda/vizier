use vizier_engine::designation_expiration::expired_designations;

pub(crate) fn expiration_preserves_survivors_and_does_not_propose_unchanged_records() {
    let current = [(1, Some(3)), (2, None), (3, Some(7)), (4, Some(3))];
    let mut evaluated = Vec::new();
    assert_eq!(
        expired_designations(&current, |record| {
            evaluated.push(record.0);
            record.1 == Some(3)
        }),
        Some(vec![(2, None), (3, Some(7))])
    );
    assert_eq!(evaluated, vec![1, 2, 3, 4]);
    assert_eq!(
        expired_designations(&current, |record| record.1 == Some(9)),
        None
    );
    assert_eq!(expired_designations(&current, |_| true), Some(Vec::new()));
    assert_eq!(expired_designations::<()>(&[], |()| true), None);
    assert_eq!(current[0], (1, Some(3)));
}
