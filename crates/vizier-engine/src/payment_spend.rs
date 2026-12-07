//! Apply a complete allocation to game-owned resource units and payment records.
use crate::{cost::ResourceRequirement, ids::CostComponentId, payment::Allocation};
use vizier_core::CheckedI64;

/// Access to a game's resource storage. Updating quantity preserves identity;
/// a game may clear its preparation state when the quantity reaches zero.
pub trait ResourceUnit: Clone {
    fn quantity(&self) -> CheckedI64;
    fn set_quantity(&mut self, quantity: CheckedI64);
}

/// Games retain spending order and the properties recorded for each payment.
pub trait SpendRules<U> {
    type Payment;
    fn requirement_order(&self) -> Vec<usize>;
    fn unit_order(&self, requirement: usize, pool: &[U]) -> Vec<usize>;
    /// A virtual payment covers the complete requirement without consuming a unit.
    fn covered_payment(&self, requirement: CostComponentId) -> Option<Self::Payment>;
    /// Capture properties before debiting the unit (including prepared resources).
    fn payment(&self, requirement: CostComponentId, unit: &U, amount: CheckedI64) -> Self::Payment;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spent<U, P> {
    /// All updated units, including exhausted ones. The game owns their removal.
    pub pool: Vec<U>,
    pub record: super::payment_record::PaymentRecord<P>,
}

/// Spend one complete allocation atomically, retaining game-owned provenance.
/// Refuses malformed quantities, dimensions, permutations, uncovered costs,
/// double coverage and overdraw. The input pool is never mutated.
#[must_use]
pub fn spend<U: ResourceUnit, Q: ResourceRequirement, R: SpendRules<U>>(
    pool: &[U],
    requirements: &[Q],
    allocation: &Allocation,
    rules: &R,
) -> Option<Spent<U, R::Payment>> {
    let count = requirements.len();
    let order = rules.requirement_order();
    if allocation.unpaid.len() != count
        || allocation.paid.len() != count
        || allocation.unpaid.iter().any(|amount| *amount != 0)
        || pool.iter().any(|unit| unit.quantity() < CheckedI64::ZERO)
        || !permutation(&order, count)
    {
        return None;
    }
    let mut remaining = pool.to_vec();
    let mut payments = Vec::new();
    for index in order {
        let requirement = CostComponentId(u32::try_from(index).ok()?);
        let needed = requirements[index].amount();
        let paid = &allocation.paid[index];
        if needed < CheckedI64::ZERO || paid.len() != pool.len() || paid.iter().any(|n| *n < 0) {
            return None;
        }
        let covered = rules.covered_payment(requirement);
        let total = paid
            .iter()
            .try_fold(0_i64, |sum, amount| sum.checked_add(*amount))?;
        if covered.is_some() {
            if total != 0 {
                return None;
            }
        } else if total != needed.get() {
            return None;
        }
        if let Some(payment) = covered {
            payments.push(payment);
        }
        let units = rules.unit_order(index, pool);
        if !permutation(&units, pool.len()) {
            return None;
        }
        for unit_index in units {
            let amount = CheckedI64::new(paid[unit_index]);
            if amount == CheckedI64::ZERO {
                continue;
            }
            let unit = &mut remaining[unit_index];
            if amount > unit.quantity() {
                return None;
            }
            let after = unit.quantity().checked_sub(amount).ok()?;
            payments.push(rules.payment(requirement, unit, amount));
            unit.set_quantity(after);
        }
    }
    Some(Spent {
        pool: remaining,
        record: super::payment_record::PaymentRecord { payments },
    })
}

fn permutation(order: &[usize], count: usize) -> bool {
    if order.len() != count {
        return false;
    }
    let mut seen = vec![false; count];
    order.iter().all(|&index| {
        seen.get_mut(index)
            .is_some_and(|seen| !std::mem::replace(seen, true))
    })
}
