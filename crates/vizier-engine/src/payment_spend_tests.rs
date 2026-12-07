use crate::{
    cost::ResourceRequirement,
    ids::CostComponentId,
    payment::Allocation,
    payment_record::{PaymentProvenance, PaymentRecord},
    payment_spend::{ResourceUnit, SpendRules, spend},
};
use vizier_core::CheckedI64;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Unit {
    amount: CheckedI64,
    source: u32,
    event: u64,
    prepared: bool,
}
impl ResourceUnit for Unit {
    fn quantity(&self) -> CheckedI64 {
        self.amount
    }
    fn set_quantity(&mut self, amount: CheckedI64) {
        self.amount = amount;
        self.prepared = false;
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
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row<S = u32, E = u64> {
    requirement: CostComponentId,
    amount: CheckedI64,
    source: S,
    event: E,
    prepared: bool,
}
impl<S, E> PaymentProvenance for Row<S, E> {
    type Source = S;
    type Event = E;
    type Mapped<T, F> = Row<T, F>;
    fn map_references<T, F, Error>(
        &self,
        source: &mut impl FnMut(&S) -> Result<T, Error>,
        event: &mut impl FnMut(&E) -> Result<F, Error>,
    ) -> Result<Row<T, F>, Error> {
        Ok(Row {
            requirement: self.requirement,
            amount: self.amount,
            source: source(&self.source)?,
            event: event(&self.event)?,
            prepared: self.prepared,
        })
    }
}
struct Rules {
    order: Vec<usize>,
    units: Vec<usize>,
    covered: bool,
}
impl SpendRules<Unit> for Rules {
    type Payment = Row;
    fn requirement_order(&self) -> Vec<usize> {
        self.order.clone()
    }
    fn unit_order(&self, _: usize, _: &[Unit]) -> Vec<usize> {
        self.units.clone()
    }
    fn covered_payment(&self, requirement: CostComponentId) -> Option<Row> {
        self.covered.then_some(Row {
            requirement,
            amount: CheckedI64::new(3),
            source: 99,
            event: 0,
            prepared: false,
        })
    }
    fn payment(&self, requirement: CostComponentId, unit: &Unit, amount: CheckedI64) -> Row {
        Row {
            requirement,
            amount,
            source: unit.source,
            event: unit.event,
            prepared: unit.prepared,
        }
    }
}
fn pool() -> Vec<Unit> {
    vec![
        Unit {
            amount: CheckedI64::new(3),
            source: 10,
            event: 40,
            prepared: true,
        },
        Unit {
            amount: CheckedI64::new(5),
            source: 20,
            event: 50,
            prepared: true,
        },
    ]
}
fn requirements(amounts: &[i64]) -> Vec<Requirement> {
    amounts
        .iter()
        .map(|amount| Requirement(CheckedI64::new(*amount)))
        .collect()
}
#[test]
fn spending_preserves_rule_order_and_captures_properties_before_each_debit() {
    let pool = pool();
    let before = pool.clone();
    let allocation = Allocation {
        paid: vec![vec![1, 2], vec![2, 1]],
        unpaid: vec![0, 0],
    };
    let spent = spend(
        &pool,
        &requirements(&[3, 3]),
        &allocation,
        &Rules {
            order: vec![1, 0],
            units: vec![1, 0],
            covered: false,
        },
    )
    .unwrap();
    assert_eq!(pool, before);
    assert_eq!(
        spent
            .pool
            .iter()
            .map(|unit| unit.amount.get())
            .collect::<Vec<_>>(),
        [0, 2]
    );
    assert_eq!(
        spent
            .record
            .payments
            .iter()
            .map(|row| (
                row.requirement.0,
                row.source,
                row.amount.get(),
                row.prepared
            ))
            .collect::<Vec<_>>(),
        [
            (1, 20, 1, true),
            (1, 10, 2, true),
            (0, 20, 2, false),
            (0, 10, 1, false)
        ]
    );
    assert_eq!(
        spent
            .record
            .payments
            .iter()
            .map(|row| row.event)
            .collect::<Vec<_>>(),
        [50, 40, 50, 40]
    );
}
#[test]
fn virtual_coverage_records_payment_without_consuming_units() {
    let pool = pool();
    let rules = Rules {
        order: vec![0],
        units: vec![0, 1],
        covered: true,
    };
    let allocation = Allocation {
        paid: vec![vec![0, 0]],
        unpaid: vec![0],
    };
    let spent = spend(&pool, &requirements(&[3]), &allocation, &rules).unwrap();
    assert_eq!(spent.pool, pool);
    assert_eq!(spent.record.payments.len(), 1);
    assert_eq!(spent.record.payments[0].source, 99);
    let double = Allocation {
        paid: vec![vec![1, 2]],
        unpaid: vec![0],
    };
    assert!(spend(&pool, &requirements(&[3]), &double, &rules).is_none());
}
#[test]
fn invalid_allocations_and_orders_refuse_without_debiting_the_pool() {
    for case in 0..12 {
        let pool = pool();
        let before = pool.clone();
        let mut rules = Rules {
            order: vec![0, 1],
            units: vec![0, 1],
            covered: false,
        };
        let mut allocation = Allocation {
            paid: vec![vec![2, 1], vec![1, 2]],
            unpaid: vec![0, 0],
        };
        match case {
            0 => allocation.unpaid[0] = 1,
            1 => {
                allocation.unpaid.pop();
            }
            2 => {
                allocation.paid.pop();
            }
            3 => {
                allocation.paid[0].pop();
            }
            4 => allocation.paid[0][0] = -1,
            5 => allocation.paid[0][0] = 0,
            6 => allocation.paid[1] = vec![2, 1], // overspend the first unit across rows
            7 => rules.order = vec![0, 0],
            8 => rules.order = vec![0, 2],
            9 => rules.units = vec![1, 1],
            10 => rules.units = vec![0],
            11 => allocation.paid[0] = vec![i64::MAX, 1],
            _ => unreachable!(),
        }
        assert!(
            spend(&pool, &requirements(&[3, 3]), &allocation, &rules).is_none(),
            "case {case}"
        );
        assert_eq!(pool, before);
    }
}
#[test]
fn zero_costs_and_large_quantities_do_not_expand_individual_units() {
    let pool = vec![Unit {
        amount: CheckedI64::new(i64::MAX),
        source: 7,
        event: 8,
        prepared: false,
    }];
    let rules = Rules {
        order: vec![0, 1],
        units: vec![0],
        covered: false,
    };
    let allocation = Allocation {
        paid: vec![vec![0], vec![i64::MAX]],
        unpaid: vec![0, 0],
    };
    let spent = spend(&pool, &requirements(&[0, i64::MAX]), &allocation, &rules).unwrap();
    assert_eq!(spent.record.payments.len(), 1);
    assert_eq!(spent.record.payments[0].amount.get(), i64::MAX);
    assert_eq!(spent.pool[0].amount.get(), 0);
}
#[test]
fn record_rebinding_preserves_order_quantities_and_game_owned_properties() {
    let record = PaymentRecord {
        payments: vec![
            Row {
                requirement: CostComponentId(3),
                amount: CheckedI64::new(5),
                source: 1,
                event: 2,
                prepared: true,
            },
            Row {
                requirement: CostComponentId(4),
                amount: CheckedI64::new(6),
                source: 3,
                event: 4,
                prepared: false,
            },
        ],
    };
    let mapped = record
        .try_map_references(|source| Ok::<_, ()>(source + 10), |event| Ok(event + 20))
        .unwrap();
    assert_eq!(
        mapped
            .payments
            .iter()
            .map(|row| (
                row.requirement.0,
                row.source,
                row.event,
                row.amount.get(),
                row.prepared
            ))
            .collect::<Vec<_>>(),
        [(3, 11, 22, 5, true), (4, 13, 24, 6, false)]
    );
    let before = record.clone();
    assert_eq!(
        record.try_map_references(
            |source| if *source == 3 {
                Err("source")
            } else {
                Ok(*source)
            },
            |event| Ok(*event)
        ),
        Err("source")
    );
    assert_eq!(
        record.try_map_references(|source| Ok(*source), |_| Err::<u64, _>("event")),
        Err("event")
    );
    assert_eq!(record, before);
}
