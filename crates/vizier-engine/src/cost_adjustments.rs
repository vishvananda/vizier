//! Ordered cost adjustments over game-owned resource requirements.
use crate::cost::{CostAdjustment, ResourceRequirement, reduce_cost};
use vizier_core::CheckedI64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Adjustment<R, S> {
    Increase {
        source: S,
        requirement: R,
    },
    Reduction {
        source: S,
        amount: u32,
        minimum_total: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedAdjustments<S> {
    pub increases: Vec<CostAdjustment<S>>,
    pub reductions: Vec<CostAdjustment<S>>,
}

/// Game-specific reductions interleaved with the common increase/reduction pass.
/// Hooks retain their own eligibility, provenance and refusal conditions.
pub trait AdjustmentHooks<R, S> {
    /// Runs after all increases and before the supplied reductions.
    fn before_reductions(&self, _requirements: &mut Vec<R>) -> Option<Vec<CostAdjustment<S>>> {
        Some(Vec::new())
    }
    /// Runs after all supplied reductions.
    fn after_reductions(&self, _requirements: &mut Vec<R>) -> Option<Vec<CostAdjustment<S>>> {
        Some(Vec::new())
    }
}

pub struct NoAdjustmentHooks;
impl<R, S> AdjustmentHooks<R, S> for NoAdjustmentHooks {}

/// Apply every increase before any reduction, preserving source order within
/// each stage and recording the amount actually reduced. Requirements and
/// increases must already have validated nonnegative quantities. Zero increases remain
/// recorded; ordinary zero reductions do not. Hooks own their returned records.
///
/// Returns `None` on arithmetic or hook refusal. As in the original Magic cost
/// pass, the caller owns the disposable calculation: failure may leave partial
/// changes in `requirements`, but must never commit a payment.
#[must_use]
pub fn apply<R: ResourceRequirement + Clone, S: Clone>(
    requirements: &mut Vec<R>,
    adjustments: &[Adjustment<R, S>],
    hooks: &impl AdjustmentHooks<R, S>,
) -> Option<AppliedAdjustments<S>> {
    apply_ordered(requirements, adjustments, hooks, false)
}

/// Choose a legal reduction order that applies higher floors before lower
/// ones. A floor limits only its own reduction: an independently applicable
/// reduction may still take that cost below the floor afterward. Increase
/// order and ties in floor order remain stable, including provenance.
#[must_use]
pub fn apply_with_floor_first<R: ResourceRequirement + Clone, S: Clone>(
    requirements: &mut Vec<R>,
    adjustments: &[Adjustment<R, S>],
    hooks: &impl AdjustmentHooks<R, S>,
) -> Option<AppliedAdjustments<S>> {
    apply_ordered(requirements, adjustments, hooks, true)
}

fn apply_ordered<R: ResourceRequirement + Clone, S: Clone>(
    requirements: &mut Vec<R>,
    adjustments: &[Adjustment<R, S>],
    hooks: &impl AdjustmentHooks<R, S>,
    floor_first: bool,
) -> Option<AppliedAdjustments<S>> {
    let mut increases = Vec::new();
    for adjustment in adjustments {
        if let Adjustment::Increase {
            source,
            requirement,
        } = adjustment
        {
            increases.push(CostAdjustment {
                source: source.clone(),
                amount: requirement.amount(),
            });
            requirements.push(requirement.clone());
        }
    }
    let mut reductions = Vec::new();
    if floor_first {
        let mut bounded = adjustments
            .iter()
            .filter_map(|adjustment| match adjustment {
                Adjustment::Reduction { minimum_total, .. } if *minimum_total > 0 => {
                    Some((std::cmp::Reverse(*minimum_total), adjustment))
                }
                Adjustment::Increase { .. } | Adjustment::Reduction { .. } => None,
            })
            .collect::<Vec<_>>();
        bounded.sort_by_key(|(floor, _)| *floor);
        for (_, adjustment) in bounded {
            apply_reduction(requirements, adjustment, &mut reductions)?;
        }
    }
    reductions.extend(hooks.before_reductions(requirements)?);
    for adjustment in adjustments {
        if !floor_first
            || matches!(
                adjustment,
                Adjustment::Reduction {
                    minimum_total: 0,
                    ..
                }
            )
        {
            apply_reduction(requirements, adjustment, &mut reductions)?;
        }
    }
    reductions.extend(hooks.after_reductions(requirements)?);
    Some(AppliedAdjustments {
        increases,
        reductions,
    })
}

fn apply_reduction<R: ResourceRequirement, S: Clone>(
    requirements: &mut Vec<R>,
    adjustment: &Adjustment<R, S>,
    reductions: &mut Vec<CostAdjustment<S>>,
) -> Option<()> {
    if let Adjustment::Reduction {
        source,
        amount,
        minimum_total,
    } = adjustment
    {
        let amount = reduce_cost(requirements, *amount, *minimum_total).ok()?;
        if amount > CheckedI64::ZERO {
            reductions.push(CostAdjustment {
                source: source.clone(),
                amount,
            });
        }
    }
    Some(())
}

#[cfg(test)]
#[path = "cost_adjustments_tests.rs"]
mod tests;
