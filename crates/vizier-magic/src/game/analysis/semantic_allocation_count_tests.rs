use super::*;

#[test]
fn exact_binomials_match_small_integer_oracle() {
    for n in 0..=40 {
        let actual = Count::binomials(n).unwrap();
        let mut expected = 1_u128;
        for (k, count) in actual.iter().enumerate() {
            assert_eq!(count.as_u128(), Some(expected));
            if k < n as usize {
                expected = expected * (u128::from(n) - k as u128) / (k as u128 + 1);
            }
        }
    }
}

#[test]
fn full_zone_bound_counts_fit_without_rounding_or_overflow() {
    let row = Count::binomials(MAX_CARDS).unwrap();
    for k in 0..=MAX_CARDS as usize {
        assert_eq!(row[k], row[MAX_CARDS as usize - k]);
    }
    let sum = row
        .iter()
        .try_fold(Count::ZERO, |sum, count| sum.add(*count))
        .unwrap();
    let mut expected = Count::ZERO;
    expected.0[MAX_CARDS as usize / 64] = 1;
    assert_eq!(sum, expected);
    assert!(row[MAX_CARDS as usize / 2].as_u128().is_none());
    assert_eq!(
        Count::binomials(MAX_CARDS + 1),
        Err(SimulationError::WorkBudget)
    );
}

#[test]
fn word_carries_products_and_borrows_are_exact() {
    let maximum = Count::small(u64::MAX);
    let squared = maximum.multiply(maximum).unwrap();
    assert_eq!(squared.as_u128(), Some(u128::from(u64::MAX).pow(2)));
    assert_eq!(
        squared.add(maximum).unwrap().subtract(squared).unwrap(),
        maximum
    );
    assert_eq!(
        Count::ZERO.subtract(Count::ONE),
        Err(SimulationError::InvalidObservation)
    );
    assert_eq!(
        Count([u64::MAX; WORDS]).add(Count::ONE),
        Err(SimulationError::WorkBudget)
    );
}

#[test]
fn integer_tickets_are_bounded_and_reproducible_above_u128() {
    let bound = Count::binomials(256).unwrap()[128];
    let mut first = DeterministicRng::new_domain(b"allocation-count-test", &[], [9; 32], 0);
    let mut second = first.clone();
    let draws = (0..64)
        .map(|_| bound.draw(&mut first).unwrap())
        .collect::<Vec<_>>();
    for expected in &draws {
        assert_eq!(*expected, bound.draw(&mut second).unwrap());
        assert_eq!(expected.compare(bound), Ordering::Less);
    }
    assert!(draws.windows(2).any(|pair| pair[0] != pair[1]));
    assert_eq!(
        Count::ZERO.draw(&mut first),
        Err(SimulationError::InvalidObservation)
    );
}
