//! Shared cost records and quantity arithmetic over game-owned requirements.
//!
//! The game chooses requirement kinds, eligible reductions and the sequence of
//! cost stages. These operations neither choose a payment nor spend resources.

use vizier_core::{CheckedI64, NumericOverflow};

pub use crate::cost_record::LockedCost;
use crate::ids::CostComponentId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostAlternative<K, S> {
    pub id: u16,
    pub components: Vec<CostComponent<K, S>>,
    pub source: S,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostComponent<K, S> {
    pub id: CostComponentId,
    pub kind: K,
    pub source: Option<S>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostAdjustment<S> {
    pub source: S,
    pub amount: CheckedI64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostMinimum<S> {
    pub source: S,
    pub minimum: CheckedI64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostStage {
    Alternative,
    Additional,
    Increase,
    Reduction,
    Minimum,
}

/// Quantity access and eligibility supplied by the game's resource rules.
/// Requirements must already be validated as nonnegative before reduction.
pub trait ResourceRequirement: Sized {
    fn amount(&self) -> CheckedI64;
    /// Replace only the quantity, preserving the complete requirement kind.
    #[must_use]
    fn with_amount(self, amount: CheckedI64) -> Self;
    /// The reducible quantity, or `None` when this kind cannot be reduced.
    fn reducible_amount(&mut self) -> Option<&mut CheckedI64>;
}

/// Scale one requirement without changing its kind or eligibility.
///
/// # Errors
/// Returns a numeric overflow rather than wrapping the quantity.
pub fn scale_requirement<R: ResourceRequirement>(
    requirement: R,
    multiplier: i64,
) -> Result<R, NumericOverflow> {
    let amount = requirement
        .amount()
        .get()
        .checked_mul(multiplier)
        .ok_or(NumericOverflow)?;
    Ok(requirement.with_amount(CheckedI64::new(amount)))
}

/// Reduce eligible quantities in their existing order, bounded by the total
/// cost's floor. Ineligible kinds contribute to the total but are never reduced.
/// Remove zero-quantity requirements after applying the reduction.
///
/// # Errors
/// Returns numeric overflow if a cost's total or reduction cannot be represented.
/// Callers own validation and the surrounding cost-calculation transaction.
pub fn reduce_cost<R: ResourceRequirement>(
    requirements: &mut Vec<R>,
    amount: u32,
    minimum_total: u32,
) -> Result<CheckedI64, NumericOverflow> {
    let total = requirements
        .iter()
        .try_fold(CheckedI64::ZERO, |total, requirement| {
            total.checked_add(requirement.amount())
        })?;
    let reducible_above_floor = total
        .checked_sub(CheckedI64::new(i64::from(minimum_total)))?
        .get()
        .max(0);
    let mut remaining = i64::from(amount).min(reducible_above_floor);
    let mut applied = 0_i64;
    for requirement in requirements.iter_mut() {
        let Some(quantity) = requirement.reducible_amount() else {
            continue;
        };
        let reduction = remaining.min(quantity.get());
        *quantity = quantity.checked_sub(CheckedI64::new(reduction))?;
        remaining -= reduction;
        applied = applied.checked_add(reduction).ok_or(NumericOverflow)?;
        if remaining == 0 {
            break;
        }
    }
    requirements.retain(|requirement| requirement.amount() > CheckedI64::ZERO);
    Ok(CheckedI64::new(applied))
}

#[cfg(test)]
#[path = "cost_tests.rs"]
mod tests;
