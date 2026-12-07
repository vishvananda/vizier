use crate::{
    cost::ResourceRequirement,
    ids::CostComponentId,
    payment_plan::{AllocationRules, allocation, payment},
    payment_spend::{ResourceUnit, SpendRules},
};
use vizier_core::CheckedI64;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Unit {
    amount: CheckedI64,
    source: u32,
}
impl ResourceUnit for Unit {
    fn quantity(&self) -> CheckedI64 {
        self.amount
    }
    fn set_quantity(&mut self, amount: CheckedI64) {
        self.amount = amount;
    }
}
struct Requirement(CheckedI64);
impl ResourceRequirement for Requirement {
    fn amount(&self) -> CheckedI64 {
        self.0
    }
    fn with_amount(self, amount: CheckedI64) -> Self {
        Self(amount)
    }
    fn reducible_amount(&mut self) -> Option<&mut CheckedI64> {
        Some(&mut self.0)
    }
}
struct Rules {
    eligible: Vec<Vec<usize>>,
    order: Vec<usize>,
    covered: Option<usize>,
    virtual_payment: Option<i64>,
    capacities: Option<Vec<i64>>,
}
impl AllocationRules<Unit> for Rules {
    fn constrain_available(&self, _pool: &[Unit], available: &mut [i64]) {
        if let Some(capacities) = &self.capacities {
            available.copy_from_slice(capacities);
        }
    }

    fn eligible_units(&self, requirement: usize, _pool: &[Unit]) -> Vec<usize> {
        self.eligible[requirement].clone()
    }
    fn covered(&self, requirement: usize) -> bool {
        self.covered == Some(requirement)
    }
}
impl SpendRules<Unit> for Rules {
    type Payment = (u32, u32, i64);
    fn requirement_order(&self) -> Vec<usize> {
        self.order.clone()
    }
    fn unit_order(&self, _requirement: usize, pool: &[Unit]) -> Vec<usize> {
        (0..pool.len()).collect()
    }
    fn covered_payment(&self, requirement: CostComponentId) -> Option<Self::Payment> {
        if self.covered == Some(usize::try_from(requirement.0).unwrap()) {
            self.virtual_payment
                .map(|amount| (requirement.0, 0, amount))
        } else {
            None
        }
    }
    fn payment(
        &self,
        requirement: CostComponentId,
        unit: &Unit,
        amount: CheckedI64,
    ) -> Self::Payment {
        (requirement.0, unit.source, amount.get())
    }
}
fn pool(amounts: &[i64]) -> Vec<Unit> {
    amounts
        .iter()
        .enumerate()
        .map(|(index, amount)| Unit {
            source: u32::try_from(index).unwrap() + 10,
            amount: CheckedI64::new(*amount),
        })
        .collect()
}
fn requirements(amounts: &[i64]) -> Vec<Requirement> {
    amounts
        .iter()
        .map(|amount| Requirement(CheckedI64::new(*amount)))
        .collect()
}

#[test]
fn later_restrictions_reassign_earlier_units_without_losing_source_identity() {
    let pool = pool(&[1, 1]);
    let rules = Rules {
        eligible: vec![vec![0, 1], vec![0]],
        order: vec![0, 1],
        covered: None,
        virtual_payment: None,
        capacities: None,
    };
    let spent = payment(&pool, &requirements(&[1, 1]), &rules).unwrap();
    assert_eq!(spent.record.payments, [(0, 11, 1), (1, 10, 1)]);
    assert!(
        spent
            .pool
            .iter()
            .all(|unit| unit.amount == CheckedI64::ZERO)
    );
    assert_eq!(pool[0].amount.get(), 1);
    assert_eq!(pool[1].amount.get(), 1);
}

#[test]
fn ranked_eligibility_and_record_order_remain_separate() {
    let pool = pool(&[4, 3]);
    let rules = Rules {
        eligible: vec![vec![1, 0], vec![0]],
        order: vec![1, 0],
        covered: None,
        virtual_payment: None,
        capacities: None,
    };
    let spent = payment(&pool, &requirements(&[5, 1]), &rules).unwrap();
    assert_eq!(spent.record.payments, [(1, 10, 1), (0, 10, 2), (0, 11, 3)]);
    assert_eq!(spent.pool[0].amount.get(), 1);
    assert_eq!(spent.pool[1].amount.get(), 0);
}

#[test]
fn partial_plans_expose_unpaid_rows_but_cannot_emit_payments() {
    let pool = pool(&[1]);
    let before = pool.clone();
    let rules = Rules {
        eligible: vec![vec![0], vec![0]],
        order: vec![0, 1],
        covered: None,
        virtual_payment: None,
        capacities: None,
    };
    let requirements = requirements(&[1, 1]);
    assert_eq!(
        allocation(&pool, &requirements, &rules).unwrap().unpaid,
        [0, 1]
    );
    assert!(payment(&pool, &requirements, &rules).is_none());
    assert_eq!(pool, before);
}

#[test]
fn virtual_coverage_requires_a_record_only_for_positive_costs() {
    let mut rules = Rules {
        eligible: vec![vec![]],
        order: vec![0],
        covered: Some(0),
        virtual_payment: Some(9),
        capacities: None,
    };
    let spent = payment::<Unit, _, _>(&[], &requirements(&[9]), &rules).unwrap();
    assert_eq!(spent.record.payments, [(0, 0, 9)]);
    rules.virtual_payment = None;
    assert!(payment::<Unit, _, _>(&[], &requirements(&[9]), &rules).is_none());
    assert!(
        payment::<Unit, _, _>(&[], &requirements(&[0]), &rules)
            .unwrap()
            .record
            .payments
            .is_empty()
    );
}

#[test]
fn invalid_rule_indices_orders_and_quantities_refuse() {
    for case in 0..5 {
        let mut pool = pool(&[1]);
        let mut requirements = requirements(&[1]);
        let mut rules = Rules {
            eligible: vec![vec![0]],
            order: vec![0],
            covered: None,
            virtual_payment: None,
            capacities: None,
        };
        match case {
            0 => rules.eligible[0] = vec![1],
            1 => rules.order = vec![1],
            2 => rules.order = vec![0, 0],
            3 => pool[0].amount = CheckedI64::new(-1),
            4 => requirements[0].0 = CheckedI64::new(-1),
            _ => unreachable!(),
        }
        let before = pool.clone();
        assert!(payment(&pool, &requirements, &rules).is_none());
        assert_eq!(pool, before);
    }
}

#[test]
fn spending_caps_preserve_unspent_units_and_cannot_create_resources() {
    let pool = pool(&[5]);
    let mut rules = Rules {
        eligible: vec![vec![0]],
        order: vec![0],
        covered: None,
        virtual_payment: None,
        capacities: Some(vec![2]),
    };
    assert_eq!(
        allocation(&pool, &requirements(&[3]), &rules)
            .unwrap()
            .unpaid,
        [1]
    );
    assert!(payment(&pool, &requirements(&[3]), &rules).is_none());
    let spent = payment(&pool, &requirements(&[2]), &rules).unwrap();
    assert_eq!(spent.record.payments, [(0, 10, 2)]);
    assert_eq!(spent.pool[0].amount.get(), 3);
    assert_eq!(pool[0].amount.get(), 5);
    for capacity in [-1, 6] {
        rules.capacities = Some(vec![capacity]);
        assert!(allocation(&pool, &requirements(&[1]), &rules).is_none());
    }
}
