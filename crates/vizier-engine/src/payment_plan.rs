//! Allocation and spending over game-owned pools and resource rules.
use crate::{
    cost::ResourceRequirement,
    payment::{Allocation, allocate},
    payment_spend::{ResourceUnit, SpendRules, Spent, spend},
};

/// The producer planner supplies a pool; these hooks supply its spend eligibility.
/// Matching and payment emission share the requirement order in `SpendRules`.
pub trait AllocationRules<U>: SpendRules<U> {
    /// Eligible pool indices in preference order, including alternate-kind ranks.
    fn eligible_units(&self, requirement: usize, pool: &[U]) -> Vec<usize>;
    /// Whether a rule covers this requirement without consuming the pool.
    /// Positive covered requirements must also supply a `covered_payment`.
    fn covered(&self, requirement: usize) -> bool;
    /// Apply game-owned spending caps without increasing any pool quantity.
    /// The shared planner rejects negative or increased capacities.
    fn constrain_available(&self, _pool: &[U], _available: &mut [i64]) {}
}

/// Allocate a game-owned pool, retaining unpaid quantities for planning queries.
/// Invalid quantities, dimensions, indices or requirement orders return `None`.
#[must_use]
pub fn allocation<U: ResourceUnit, Q: ResourceRequirement, R: AllocationRules<U>>(
    pool: &[U],
    requirements: &[Q],
    rules: &R,
) -> Option<Allocation> {
    allocation_with_fixed(pool, requirements, rules, &[])
}

fn allocation_with_fixed<U: ResourceUnit, Q: ResourceRequirement, R: AllocationRules<U>>(
    pool: &[U],
    requirements: &[Q],
    rules: &R,
    fixed: &[(usize, usize)],
) -> Option<Allocation> {
    let mut available = pool
        .iter()
        .map(|unit| unit.quantity().get())
        .collect::<Vec<_>>();
    if available.iter().any(|amount| *amount < 0) {
        return None;
    }
    rules.constrain_available(pool, &mut available);
    if available
        .iter()
        .zip(pool)
        .any(|(amount, unit)| *amount < 0 || *amount > unit.quantity().get())
    {
        return None;
    }
    let mut required = requirements
        .iter()
        .map(|row| row.amount().get())
        .collect::<Vec<_>>();
    let eligible = (0..requirements.len())
        .map(|index| rules.eligible_units(index, pool))
        .collect::<Vec<_>>();
    let covered = (0..requirements.len())
        .map(|index| rules.covered(index))
        .collect::<Vec<_>>();
    for &(requirement, unit) in fixed {
        if *covered.get(requirement)? || !eligible.get(requirement)?.contains(&unit) {
            return None;
        }
        let capacity = available.get_mut(unit)?;
        *capacity = capacity.checked_sub(1)?;
        let amount = &mut required[requirement];
        *amount = amount.checked_sub(1)?;
    }
    let mut allocation = allocate(
        &available,
        &required,
        &eligible,
        &rules.requirement_order(),
        &covered,
    )?;
    for &(requirement, unit) in fixed {
        let paid = &mut allocation.paid[requirement][unit];
        *paid = paid.checked_add(1)?;
    }
    Some(allocation)
}

/// Plan a complete payment without mutating resources or producing events.
/// Incomplete allocation returns `None`; successful records capture properties
/// before expenditure. Games commit any planned production and the resulting
/// resource changes through their own transaction/reducer.
#[must_use]
pub fn payment<U: ResourceUnit, Q: ResourceRequirement, R: AllocationRules<U>>(
    pool: &[U],
    requirements: &[Q],
    rules: &R,
) -> Option<Spent<U, R::Payment>> {
    payment_with_fixed(pool, requirements, rules, &[])
}

/// Plan a complete payment while fixing one unit at each named edge.
/// Edges are pairs of requirement and resource indices. Repeated pairs spend
/// repeated units. All fixed edges obey the same eligibility and limits as an
/// automatic allocation.
#[must_use]
pub fn payment_with_fixed<U: ResourceUnit, Q: ResourceRequirement, R: AllocationRules<U>>(
    pool: &[U],
    requirements: &[Q],
    rules: &R,
    fixed: &[(usize, usize)],
) -> Option<Spent<U, R::Payment>> {
    let allocation = allocation_with_fixed(pool, requirements, rules, fixed)?;
    spend(pool, requirements, &allocation, rules)
}
