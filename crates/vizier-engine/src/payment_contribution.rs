//! Settle an exact contribution against eligible components of a locked cost.
use crate::cost::ResourceRequirement;
use vizier_core::CheckedI64;

/// The game chooses which components another payer may satisfy. Payment of the
/// contribution uses the normal resource allocator; this procedure splits the
/// locked cost without recalculating its increases, reductions or minima.
pub trait ContributionRules<Q> {
    fn eligible(&self, requirement: &Q) -> bool;
}

/// Return the principal payer's residual cost after an exact contribution.
/// Component positions are preserved, including exhausted quantities, so
/// subsequent payment records still name the original locked components.
/// Negative costs, overflow and contributions exceeding eligible components
/// refuse atomically. Zero contributions preserve the cost exactly.
#[must_use]
pub fn remaining_cost<Q: ResourceRequirement + Clone>(
    requirements: &[Q],
    amount: CheckedI64,
    rules: &impl ContributionRules<Q>,
) -> Option<Vec<Q>> {
    if amount < CheckedI64::ZERO || requirements.iter().any(|q| q.amount() < CheckedI64::ZERO) {
        return None;
    }
    let eligible = requirements
        .iter()
        .filter(|q| rules.eligible(q))
        .try_fold(CheckedI64::ZERO, |sum, q| sum.checked_add(q.amount()).ok())?;
    if amount > eligible {
        return None;
    }
    if amount == CheckedI64::ZERO {
        return Some(requirements.to_vec());
    }
    let mut owing = amount;
    let mut residual = Vec::new();
    for requirement in requirements {
        let paid = if rules.eligible(requirement) {
            owing.min(requirement.amount())
        } else {
            CheckedI64::ZERO
        };
        owing = owing.checked_sub(paid).ok()?;
        let left = requirement.amount().checked_sub(paid).ok()?;
        residual.push(requirement.clone().with_amount(left));
    }
    Some(residual)
}

/// The contribution's exact components in the locked cost's original order.
#[must_use]
pub fn contribution_cost<Q: ResourceRequirement + Clone>(
    requirements: &[Q],
    amount: CheckedI64,
    rules: &impl ContributionRules<Q>,
) -> Option<Vec<Q>> {
    let residual = remaining_cost(requirements, amount, rules)?;
    requirements
        .iter()
        .zip(residual)
        .map(|(original, left)| {
            Some(
                original
                    .clone()
                    .with_amount(original.amount().checked_sub(left.amount()).ok()?),
            )
        })
        .collect()
}
