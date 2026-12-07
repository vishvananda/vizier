use super::payment::allocate;
#[test]
fn flexible_sources_reassign_without_changing_direct_match_order() {
    let a = allocate(
        &[1, 1],
        &[1, 1],
        &[vec![0, 1], vec![0]],
        &[0, 1],
        &[false, false],
    )
    .unwrap();
    assert_eq!(a.unpaid, vec![0, 0]);
    assert_eq!(a.paid, vec![vec![0, 1], vec![1, 0]]);
}
#[test]
fn capacities_and_unlimited_requirements_are_not_expanded() {
    let a = allocate(
        &[i64::MAX],
        &[i64::MAX, 8],
        &[vec![0], vec![]],
        &[0, 1],
        &[false, true],
    )
    .unwrap();
    assert_eq!(a.unpaid, vec![0, 0]);
    assert_eq!(a.paid[0], vec![i64::MAX]);
}
#[test]
fn malformed_matching_inputs_are_refused() {
    assert!(allocate(&[1], &[1], &[vec![1]], &[0], &[false]).is_none());
    assert!(allocate(&[1], &[-1], &[vec![0]], &[0], &[false]).is_none());
    assert!(allocate(&[1], &[1, 1], &[vec![0], vec![0]], &[0, 0], &[false, false]).is_none());
}
fn possible(eligible: &[Vec<usize>], used: &mut [bool], index: usize) -> bool {
    if index == eligible.len() {
        return true;
    }
    for &unit in &eligible[index] {
        if !used[unit] {
            used[unit] = true;
            if possible(eligible, used, index + 1) {
                return true;
            }
            used[unit] = false;
        }
    }
    false
}
#[test]
fn residual_matcher_agrees_with_exhaustive_independent_assignment() {
    for masks in 0_u16..4096 {
        let eligible = (0..3)
            .map(|slot| {
                (0..4)
                    .filter(|unit| masks & (1 << (slot * 4 + unit)) != 0)
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let expected = possible(&eligible, &mut [false; 4], 0);
        let actual = allocate(&[1; 4], &[1; 3], &eligible, &[0, 1, 2], &[false; 3]).unwrap();
        assert_eq!(actual.unpaid.iter().all(|n| *n == 0), expected, "{masks}");
    }
}
#[test]
fn eleven_distinct_resource_kinds_match_without_a_magic_bitset() {
    let eligible = (0..11).map(|i| vec![i]).collect::<Vec<_>>();
    let order = (0..11).collect::<Vec<_>>();
    let result = allocate(&[1; 11], &[1; 11], &eligible, &order, &[false; 11]).unwrap();
    assert_eq!(result.unpaid, vec![0; 11]);
}
