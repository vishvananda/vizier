use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Requirement {
    Any(CheckedI64),
    Energy(u8, CheckedI64),
}

impl ResourceRequirement for Requirement {
    fn amount(&self) -> CheckedI64 {
        match *self {
            Self::Any(amount) | Self::Energy(_, amount) => amount,
        }
    }

    fn with_amount(self, amount: CheckedI64) -> Self {
        match self {
            Self::Any(_) => Self::Any(amount),
            Self::Energy(kind, _) => Self::Energy(kind, amount),
        }
    }

    fn reducible_amount(&mut self) -> Option<&mut CheckedI64> {
        match self {
            Self::Any(amount) => Some(amount),
            Self::Energy(_, _) => None,
        }
    }
}

fn any(amount: i64) -> Requirement {
    Requirement::Any(CheckedI64::new(amount))
}

fn energy(kind: u8, amount: i64) -> Requirement {
    Requirement::Energy(kind, CheckedI64::new(amount))
}

#[test]
fn reductions_preserve_order_and_game_specific_resource_kinds() {
    let mut requirements = vec![any(2), energy(8, 1), any(5), energy(4, 0)];
    assert_eq!(reduce_cost(&mut requirements, 4, 0), Ok(CheckedI64::new(4)));
    assert_eq!(requirements, [energy(8, 1), any(3)]);
    assert_eq!(
        reduce_cost(&mut requirements, 100, 0),
        Ok(CheckedI64::new(3))
    );
    assert_eq!(requirements, [energy(8, 1)]);
    assert_eq!(reduce_cost(&mut requirements, 100, 0), Ok(CheckedI64::ZERO));
}

#[test]
fn bounded_cost_domain_obeys_total_floor_and_eligibility() {
    for generic in 0..=5 {
        for fixed in 0..=5 {
            for reduction in 0..=8 {
                for floor in 0..=12 {
                    let mut requirements = vec![any(generic), energy(7, fixed)];
                    let applied = reduce_cost(&mut requirements, reduction, floor)
                        .unwrap()
                        .get();
                    let expected = generic
                        .min(i64::from(reduction))
                        .min((generic + fixed - i64::from(floor)).max(0));
                    assert_eq!(applied, expected);
                    assert_eq!(
                        requirements
                            .iter()
                            .map(|value| value.amount().get())
                            .sum::<i64>(),
                        generic + fixed - expected
                    );
                    assert!(
                        requirements
                            .iter()
                            .all(|value| value.amount() > CheckedI64::ZERO)
                    );
                    if fixed > 0 {
                        assert!(requirements.contains(&energy(7, fixed)));
                    }
                }
            }
        }
    }
}

#[test]
fn scaling_preserves_kind_and_overflow_fails_before_reduction() {
    assert_eq!(scale_requirement(energy(9, 3), 7), Ok(energy(9, 21)));
    assert_eq!(scale_requirement(any(8), 0), Ok(any(0)));
    assert_eq!(scale_requirement(any(i64::MAX), 2), Err(NumericOverflow));
    let mut requirements = vec![any(i64::MAX), energy(1, 1)];
    let before = requirements.clone();
    assert_eq!(reduce_cost(&mut requirements, 3, 0), Err(NumericOverflow));
    assert_eq!(requirements, before);
    assert_eq!(
        reduce_cost::<Requirement>(&mut Vec::new(), 9, 9),
        Ok(CheckedI64::ZERO)
    );
}
