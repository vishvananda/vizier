//! Contract for exact, bounded contributions to a locked cost.
use vizier_core::CheckedI64;
use vizier_engine::{
    cost::ResourceRequirement,
    payment_contribution::{ContributionRules, contribution_cost, remaining_cost},
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Requirement {
    eligible: bool,
    amount: CheckedI64,
}
impl ResourceRequirement for Requirement {
    fn amount(&self) -> CheckedI64 {
        self.amount
    }
    fn with_amount(self, amount: CheckedI64) -> Self {
        Self { amount, ..self }
    }
    fn reducible_amount(&mut self) -> Option<&mut CheckedI64> {
        self.eligible.then_some(&mut self.amount)
    }
}
struct Rules;
impl ContributionRules<Requirement> for Rules {
    fn eligible(&self, q: &Requirement) -> bool {
        q.eligible
    }
}

/// Exercise exact partial and full settlement, immutable locked costs, an
/// ineligible component, overpayment, negative values and arithmetic overflow.
///
/// # Panics
/// Panics if the shared cost split violates its contract.
pub fn check_exact_contribution() {
    let q = |eligible, amount| Requirement {
        eligible,
        amount: CheckedI64::new(amount),
    };
    let cost = vec![q(true, 2), q(false, 1), q(true, 3)];
    assert_eq!(remaining_cost(&cost, 0.into(), &Rules), Some(cost.clone()));
    assert_eq!(
        remaining_cost(&cost, 3.into(), &Rules),
        Some(vec![q(true, 0), q(false, 1), q(true, 2)])
    );
    assert_eq!(
        remaining_cost(&cost, 5.into(), &Rules),
        Some(vec![q(true, 0), q(false, 1), q(true, 0)])
    );
    assert_eq!(
        contribution_cost(&cost, 3.into(), &Rules),
        Some(vec![q(true, 2), q(false, 0), q(true, 1)])
    );
    assert_eq!(cost, vec![q(true, 2), q(false, 1), q(true, 3)]);
    assert!(remaining_cost(&cost, 6.into(), &Rules).is_none());
    assert!(remaining_cost(&cost, (-1).into(), &Rules).is_none());
    assert!(remaining_cost(&[q(true, -1)], 0.into(), &Rules).is_none());
    assert!(remaining_cost(&[q(true, i64::MAX), q(true, 1)], 1.into(), &Rules).is_none());
    assert!(remaining_cost(&[q(false, 9)], 1.into(), &Rules).is_none());
}
