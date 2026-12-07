use super::*;
use std::cell::RefCell;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Requirement {
    kind: u8,
    quantity: CheckedI64,
}
impl ResourceRequirement for Requirement {
    fn amount(&self) -> CheckedI64 {
        self.quantity
    }
    fn with_amount(mut self, amount: CheckedI64) -> Self {
        self.quantity = amount;
        self
    }
    fn reducible_amount(&mut self) -> Option<&mut CheckedI64> {
        (self.kind == 0).then_some(&mut self.quantity)
    }
}
fn unit(kind: u8, quantity: i64) -> Requirement {
    Requirement {
        kind,
        quantity: CheckedI64::new(quantity),
    }
}
fn increase(source: u8, kind: u8, quantity: i64) -> Adjustment<Requirement, u8> {
    Adjustment::Increase {
        source,
        requirement: unit(kind, quantity),
    }
}
fn reduction(source: u8, amount: u32, minimum_total: u32) -> Adjustment<Requirement, u8> {
    Adjustment::Reduction {
        source,
        amount,
        minimum_total,
    }
}
#[derive(Default)]
struct Hooks {
    observed: RefCell<Vec<Vec<Requirement>>>,
    refuse: Option<usize>,
}
impl Hooks {
    fn run(
        &self,
        requirements: &mut Vec<Requirement>,
        amount: u32,
    ) -> Option<Vec<CostAdjustment<u8>>> {
        let mut observed = self.observed.borrow_mut();
        observed.push(requirements.clone());
        if self.refuse == Some(observed.len()) {
            return None;
        }
        Some(vec![CostAdjustment {
            source: if observed.len() == 1 { 30 } else { 40 },
            amount: reduce_cost(requirements, amount, 0).ok()?,
        }])
    }
}
impl AdjustmentHooks<Requirement, u8> for Hooks {
    fn before_reductions(
        &self,
        requirements: &mut Vec<Requirement>,
    ) -> Option<Vec<CostAdjustment<u8>>> {
        self.run(requirements, 3)
    }
    fn after_reductions(
        &self,
        requirements: &mut Vec<Requirement>,
    ) -> Option<Vec<CostAdjustment<u8>>> {
        self.run(requirements, 1)
    }
}
#[test]
fn all_increases_precede_reductions_and_hooks_keep_source_order() {
    let mut requirements = vec![unit(0, 2), unit(7, 3)];
    let hooks = Hooks::default();
    let applied = apply(
        &mut requirements,
        &[
            reduction(1, 10, 6),
            increase(2, 0, 5),
            reduction(3, 1, 0),
            increase(4, 8, 1),
            increase(5, 0, 0),
            reduction(6, 0, 0),
        ],
        &hooks,
    )
    .unwrap();
    assert_eq!(
        *hooks.observed.borrow(),
        [
            vec![unit(0, 2), unit(7, 3), unit(0, 5), unit(8, 1), unit(0, 0)],
            vec![unit(7, 3), unit(0, 1), unit(8, 1)],
        ]
    );
    assert_eq!(requirements, [unit(7, 3), unit(8, 1)]);
    assert_eq!(
        applied
            .increases
            .iter()
            .map(|r| (r.source, r.amount.get()))
            .collect::<Vec<_>>(),
        [(2, 5), (4, 1), (5, 0)]
    );
    assert_eq!(
        applied
            .reductions
            .iter()
            .map(|r| (r.source, r.amount.get()))
            .collect::<Vec<_>>(),
        [(30, 3), (1, 2), (3, 1), (40, 1)]
    );
}
#[test]
fn reduction_amounts_obey_eligibility_and_floor_after_increases() {
    for generic in 0..=4 {
        for fixed in 0..=3 {
            for extra in 0..=4 {
                for discount in 0..=10 {
                    for floor in 0..=10 {
                        let mut requirements = vec![unit(0, generic), unit(9, fixed)];
                        let applied = apply(
                            &mut requirements,
                            &[reduction(2, discount, floor), increase(1, 0, extra)],
                            &NoAdjustmentHooks,
                        )
                        .unwrap();
                        let total = generic + fixed + extra;
                        let expected = (generic + extra)
                            .min(i64::from(discount))
                            .min((total - i64::from(floor)).max(0));
                        assert_eq!(
                            requirements.iter().map(|r| r.quantity.get()).sum::<i64>(),
                            total - expected
                        );
                        assert_eq!(
                            applied
                                .reductions
                                .iter()
                                .map(|r| r.amount.get())
                                .sum::<i64>(),
                            expected
                        );
                        assert!(
                            requirements
                                .iter()
                                .filter(|r| r.kind == 9)
                                .all(|r| r.quantity.get() == fixed)
                        );
                        assert_eq!(applied.reductions.is_empty(), expected == 0);
                    }
                }
            }
        }
    }
}
#[test]
fn hook_refusal_stops_later_stages_without_returning_a_record() {
    for refuse in [1, 2] {
        let hooks = Hooks {
            refuse: Some(refuse),
            ..Hooks::default()
        };
        let mut requirements = vec![unit(0, 5)];
        assert!(
            apply(
                &mut requirements,
                &[reduction(1, 1, 0), increase(2, 0, 4)],
                &hooks
            )
            .is_none()
        );
        assert_eq!(hooks.observed.borrow().len(), refuse);
        assert_eq!(
            requirements,
            [unit(0, if refuse == 1 { 5 } else { 1 }), unit(0, 4)]
        );
    }
}
#[test]
fn overflow_refuses_and_empty_adjustments_preserve_requirements() {
    let mut requirements = vec![unit(0, i64::MAX), unit(7, 1)];
    let hooks = Hooks::default();
    assert!(apply(&mut requirements, &[reduction(1, 1, 0)], &hooks).is_none());
    assert_eq!(hooks.observed.borrow().len(), 1);
    let before = requirements.clone();
    let result = apply::<_, u8>(&mut requirements, &[], &NoAdjustmentHooks).unwrap();
    assert_eq!(requirements, before);
    assert!(result.increases.is_empty());
    assert!(result.reductions.is_empty());
}

#[test]
fn optional_floor_order_keeps_zero_floor_reductions_available() {
    let adjustments = [reduction(1, 1, 0), reduction(2, 2, 1)];
    let mut source_order = vec![unit(0, 3)];
    apply(&mut source_order, &adjustments, &NoAdjustmentHooks).unwrap();
    assert_eq!(source_order, [unit(0, 1)]);

    let mut floor_first = vec![unit(0, 3)];
    let applied =
        apply_with_floor_first(&mut floor_first, &adjustments, &NoAdjustmentHooks).unwrap();
    assert!(floor_first.is_empty());
    assert_eq!(
        applied
            .reductions
            .iter()
            .map(|r| (r.source, r.amount.get()))
            .collect::<Vec<_>>(),
        [(2, 2), (1, 1)]
    );
}

#[test]
fn floor_reduction_precedes_zero_floor_hooks_without_changing_fixed_costs() {
    let mut requirements = vec![unit(0, 5), unit(7, 1)];
    let hooks = Hooks::default();
    let applied = apply_with_floor_first(&mut requirements, &[reduction(2, 3, 1)], &hooks).unwrap();
    assert_eq!(
        *hooks.observed.borrow(),
        [vec![unit(0, 2), unit(7, 1)], vec![unit(7, 1)]]
    );
    assert_eq!(requirements, [unit(7, 1)]);
    assert_eq!(applied.reductions[0].source, 2);
    assert_eq!(applied.reductions[0].amount.get(), 3);
}
