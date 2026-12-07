use super::payment::{Allocation, allocate};

#[path = "payment_reference.rs"]
mod reference;

fn assert_same(
    capacities: &[i64],
    requirements: &[i64],
    eligible: &[Vec<usize>],
    order: &[usize],
    covered: &[bool],
) {
    assert_eq!(
        allocate(capacities, requirements, eligible, order, covered),
        reference::allocate(capacities, requirements, eligible, order, covered),
        "capacities={capacities:?}, requirements={requirements:?}, eligible={eligible:?}, order={order:?}, covered={covered:?}",
    );
}

fn amounts(mut code: usize, length: usize) -> Vec<i64> {
    (0..length)
        .map(|_| {
            let amount = i64::try_from(code % 3).unwrap();
            code /= 3;
            amount
        })
        .collect()
}

fn eligibility(mask: usize, requirements: usize, reverse: bool) -> Vec<Vec<usize>> {
    (0..requirements)
        .map(|row| {
            let mut units = (0..3)
                .filter(|unit| mask & (1 << (row * 3 + unit)) != 0)
                .collect::<Vec<_>>();
            if reverse {
                units.reverse();
            }
            units
        })
        .collect()
}

#[test]
fn small_weighted_inputs_preserve_exact_assignments_and_unpaid_quantities() {
    for capacity_code in 0..27 {
        let capacities = amounts(capacity_code, 3);
        for requirement_code in 0..9 {
            let requirements = amounts(requirement_code, 2);
            for mask in 0..64 {
                for reverse in [false, true] {
                    let eligible = eligibility(mask, 2, reverse);
                    for order in [[0, 1], [1, 0]] {
                        for covered_mask in 0..4 {
                            let covered = [covered_mask & 1 != 0, covered_mask & 2 != 0];
                            assert_same(&capacities, &requirements, &eligible, &order, &covered);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn three_requirement_graphs_preserve_every_priority_order_and_coverage_combination() {
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for mask in 0..512 {
        for reverse in [false, true] {
            let eligible = eligibility(mask, 3, reverse);
            for order in orders {
                for covered_mask in 0..8 {
                    let covered = std::array::from_fn::<_, 3, _>(|i| covered_mask & (1 << i) != 0);
                    assert_same(&[1; 3], &[1; 3], &eligible, &order, &covered);
                }
            }
        }
    }
}

#[test]
fn empty_pools_duplicate_edges_and_large_quantities_keep_prior_plans() {
    assert_same(&[], &[], &[], &[], &[]);
    assert_same(&[0, 2], &[], &[], &[], &[]);
    assert_same(
        &[],
        &[3, 0, 4],
        &[vec![], vec![], vec![]],
        &[1, 0, 2],
        &[false, false, true],
    );
    assert_same(
        &[0, 0],
        &[1, 2],
        &[vec![1, 0], vec![0]],
        &[1, 0],
        &[false, false],
    );
    assert_same(
        &[i64::MAX, 2],
        &[i64::MAX, 1, 1],
        &[vec![1, 1, 0], vec![0, 0], vec![1, 0]],
        &[0, 1, 2],
        &[false; 3],
    );
    assert_same(
        &[i64::MAX],
        &[i64::MAX, i64::MAX],
        &[vec![0], vec![0]],
        &[1, 0],
        &[false; 2],
    );
    assert_same(&[0], &[i64::MAX], &[vec![]], &[0], &[true]);
}

#[test]
fn long_residual_paths_remain_unbounded_and_keep_the_same_reassignments() {
    let count = 65;
    let mut eligible = (0..count - 1).map(|i| vec![i, i + 1]).collect::<Vec<_>>();
    eligible.push(vec![0]);
    let order = (0..count).collect::<Vec<_>>();
    assert_same(
        &vec![1; count],
        &vec![1; count],
        &eligible,
        &order,
        &vec![false; count],
    );
    let actual = allocate(
        &vec![1; count],
        &vec![1; count],
        &eligible,
        &order,
        &vec![false; count],
    )
    .unwrap();
    assert_eq!(actual.unpaid, vec![0; count]);
    for i in 0..count - 1 {
        assert_eq!(actual.paid[i][i + 1], 1);
    }
    assert_eq!(actual.paid[count - 1][0], 1);
}

#[test]
fn malformed_inputs_are_still_refused_before_direct_or_exhausted_paths() {
    for (capacities, requirements, eligible, order, covered) in [
        (vec![-1], vec![1], vec![vec![0]], vec![0], vec![false]),
        (vec![0], vec![-1], vec![vec![0]], vec![0], vec![false]),
        (vec![0], vec![1], vec![vec![1]], vec![0], vec![false]),
        (vec![1], vec![1], vec![vec![0]], vec![1], vec![false]),
        (
            vec![1],
            vec![1, 1],
            vec![vec![0], vec![0]],
            vec![0, 0],
            vec![false; 2],
        ),
        (vec![0], vec![1], vec![], vec![0], vec![false]),
        (vec![0], vec![1], vec![vec![]], vec![], vec![false]),
        (vec![0], vec![1], vec![vec![]], vec![0], vec![]),
    ] {
        assert_same(&capacities, &requirements, &eligible, &order, &covered);
        assert!(allocate(&capacities, &requirements, &eligible, &order, &covered).is_none());
    }
}
