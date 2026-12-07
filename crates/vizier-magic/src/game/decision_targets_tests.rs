use super::*;

#[test]
fn target_enumeration_selects_within_one_candidate_partition() {
    let shape = shape(1, 2, 2, false, false, 4, 4).unwrap();
    let partitions = vec![vec![vec![0, 2], vec![1, 3]]];
    let complete = selections_in_partitions(&[shape], &partitions, 2).unwrap();
    assert_eq!(complete.choices, vec![vec![vec![0, 2]], vec![vec![1, 3]]]);
    assert!(complete.complete);
    let prefix = selections_in_partitions(&[shape], &partitions, 1).unwrap();
    assert!(!prefix.complete);
    assert!(partition_positions(&[0, 1], &[vec![0], vec![0, 1]]).is_err());
}

// Independent exhaustive tuples, filtered by the request's constraints.
fn reference(shape: Shape) -> Vec<Vec<usize>> {
    let mut result = Vec::new();
    for size in shape.minimum..=shape.maximum {
        for encoded in 0..shape.count.pow(u32::try_from(size).unwrap()) {
            let mut rest = encoded;
            let mut tuple = vec![0; size];
            for index in tuple.iter_mut().rev() {
                *index = rest % shape.count;
                rest /= shape.count;
            }
            if !shape.repeated && tuple.iter().collect::<BTreeSet<_>>().len() != size {
                continue;
            }
            if !shape.ordered && tuple.windows(2).any(|pair| pair[0] > pair[1]) {
                continue;
            }
            result.push(tuple);
        }
    }
    result
}

#[test]
fn target_indices_match_exhaustive_small_domains() {
    for count in 0..=4 {
        for ordered in [false, true] {
            for repeated in [false, true] {
                let shape = Shape {
                    count,
                    minimum: 0,
                    maximum: count.min(3),
                    ordered,
                    repeated,
                };
                let expected = reference(shape);
                assert_eq!(indices::prefix(shape, 1025), expected);
                for limit in 0..=expected.len() {
                    let actual = selections(&[(17, shape)], limit).unwrap();
                    assert_eq!(actual.complete, limit == expected.len());
                    assert_eq!(
                        actual.choices,
                        expected[..limit]
                            .iter()
                            .map(|x| vec![x.clone()])
                            .collect::<Vec<_>>()
                    );
                }
            }
        }
    }
}

#[test]
fn target_groups_preserve_joint_choices_and_allow_cross_group_reuse() {
    let shape = Shape {
        count: 2,
        minimum: 1,
        maximum: 1,
        ordered: false,
        repeated: false,
    };
    let result = selections(&[(99, shape), (3, shape)], 4).unwrap();
    assert!(result.complete);
    assert_eq!(
        result.choices,
        vec![
            vec![vec![0], vec![0]],
            vec![vec![0], vec![1]],
            vec![vec![1], vec![0]],
            vec![vec![1], vec![1]]
        ]
    );
    assert!(!selections(&[(99, shape), (3, shape)], 3).unwrap().complete);
}

#[test]
fn impossible_target_domain_is_complete_and_empty() {
    let impossible = shape(0, 1, 2, false, false, 0, 0).unwrap();
    let result = selections(&[impossible], 0).unwrap();
    assert!(result.complete && result.choices.is_empty());
    let empty = shape(0, 0, u32::MAX, false, true, 0, 0).unwrap();
    assert_eq!(
        selections(&[empty], 1).unwrap().choices,
        vec![vec![Vec::<usize>::new()]]
    );
}

#[test]
fn target_domain_rejects_malformed_and_oversized_requests() {
    assert!(matches!(
        shape(0, 2, 1, false, false, 2, 2),
        Err(DecisionEnumerationError::InvalidRequest)
    ));
    assert!(matches!(
        shape(0, 0, 1, false, false, 2, 1),
        Err(DecisionEnumerationError::InvalidRequest)
    ));
    let one = shape(1, 0, 1, false, false, 1, 1).unwrap();
    assert_eq!(
        selections(&[], 1),
        Err(DecisionEnumerationError::InvalidRequest)
    );
    assert_eq!(
        selections(&[one, one], 1),
        Err(DecisionEnumerationError::InvalidRequest)
    );
    assert_eq!(
        selections(&[one], 1025),
        Err(DecisionEnumerationError::Limit)
    );
    let huge = shape(0, 0, u32::MAX, false, true, 1, 1).unwrap();
    assert_eq!(selections(&[huge], 1), Err(DecisionEnumerationError::Limit));
    assert_eq!(
        preflight(65, [0].into_iter(), 1),
        Err(DecisionEnumerationError::Limit)
    );
    assert_eq!(
        preflight(2, [usize::MAX, usize::MAX].into_iter(), 1),
        Err(DecisionEnumerationError::Limit)
    );
}
