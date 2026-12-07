//! Locked costs and their source provenance, independent of game vocabulary.
use crate::cost::{CostAdjustment, CostAlternative, CostComponent, CostMinimum, CostStage};
use crate::cost_adjustments::AppliedAdjustments;
use crate::ids::CostComponentId;
use std::collections::BTreeMap;
use vizier_core::NumericOverflow;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedCost<K, S, V, Q> {
    pub alternatives: Vec<CostAlternative<K, S>>,
    pub selected_alternative: Option<u16>,
    pub components: Vec<CostComponent<K, S>>,
    pub additions: Vec<CostAdjustment<S>>,
    pub increases: Vec<CostAdjustment<S>>,
    pub reductions: Vec<CostAdjustment<S>>,
    pub minimums: Vec<CostMinimum<S>>,
    pub chosen_variables: BTreeMap<V, Q>,
    pub calculation_order: Vec<CostStage>,
}

impl<K, S, V, Q> LockedCost<K, S, V, Q> {
    /// Build final components in requirement order with consecutive identities.
    ///
    /// # Errors
    /// Returns overflow when a component identity cannot be represented.
    pub fn from_kinds(kinds: impl IntoIterator<Item = K>) -> Result<Self, NumericOverflow> {
        let mut result = Self {
            alternatives: Vec::new(),
            selected_alternative: None,
            components: Vec::new(),
            additions: Vec::new(),
            increases: Vec::new(),
            reductions: Vec::new(),
            minimums: Vec::new(),
            chosen_variables: BTreeMap::new(),
            calculation_order: Vec::new(),
        };
        for kind in kinds {
            result.push_component(kind, None, None)?;
        }
        Ok(result)
    }

    /// Append a component, optionally recording its individual cost stage.
    /// Repeated stages are retained: separate additional groups are distinct.
    ///
    /// # Errors
    /// Returns overflow before mutation if the next identity is unrepresentable.
    pub fn push_component(
        &mut self,
        kind: K,
        source: Option<S>,
        stage: Option<CostStage>,
    ) -> Result<CostComponentId, NumericOverflow> {
        let id =
            CostComponentId(u32::try_from(self.components.len()).map_err(|_| NumericOverflow)?);
        self.components.push(CostComponent { id, kind, source });
        if let Some(stage) = stage {
            self.calculation_order.push(stage);
        }
        Ok(id)
    }

    /// Retain applied adjustments in order, recording each nonempty stage once.
    /// Quantities, eligibility and application belong to the cost calculation.
    pub fn record_adjustments(&mut self, applied: AppliedAdjustments<S>) {
        if !applied.increases.is_empty() {
            self.increases.extend(applied.increases);
            if !self.calculation_order.contains(&CostStage::Increase) {
                self.calculation_order.push(CostStage::Increase);
            }
        }
        if !applied.reductions.is_empty() {
            self.reductions.extend(applied.reductions);
            if !self.calculation_order.contains(&CostStage::Reduction) {
                self.calculation_order.push(CostStage::Reduction);
            }
        }
    }
}

impl<K: Clone, S, V: Clone, Q: Clone> LockedCost<K, S, V, Q> {
    /// Preserve every locked field while translating its source references.
    ///
    /// # Errors
    /// Propagates any missing or unauthorized source binding.
    pub fn try_map_sources<T, E>(
        &self,
        mut source: impl FnMut(&S) -> Result<T, E>,
    ) -> Result<LockedCost<K, T, V, Q>, E> {
        let mut components = |values: &[CostComponent<K, S>]| {
            values
                .iter()
                .map(|value| {
                    Ok(CostComponent {
                        id: value.id,
                        kind: value.kind.clone(),
                        source: value.source.as_ref().map(&mut source).transpose()?,
                    })
                })
                .collect::<Result<Vec<_>, E>>()
        };
        let main = components(&self.components)?;
        let alternatives = self
            .alternatives
            .iter()
            .map(|value| components(&value.components))
            .collect::<Result<Vec<_>, _>>()?;
        let alternatives = self
            .alternatives
            .iter()
            .zip(alternatives)
            .map(|(value, components)| {
                Ok(CostAlternative {
                    id: value.id,
                    components,
                    source: source(&value.source)?,
                })
            })
            .collect::<Result<_, E>>()?;
        let mut adjustments = |values: &[CostAdjustment<S>]| {
            values
                .iter()
                .map(|value| {
                    Ok(CostAdjustment {
                        source: source(&value.source)?,
                        amount: value.amount,
                    })
                })
                .collect::<Result<Vec<_>, E>>()
        };
        let additions = adjustments(&self.additions)?;
        let increases = adjustments(&self.increases)?;
        let reductions = adjustments(&self.reductions)?;
        let minimums = self
            .minimums
            .iter()
            .map(|value| {
                Ok(CostMinimum {
                    source: source(&value.source)?,
                    minimum: value.minimum,
                })
            })
            .collect::<Result<_, E>>()?;
        Ok(LockedCost {
            alternatives,
            selected_alternative: self.selected_alternative,
            components: main,
            additions,
            increases,
            reductions,
            minimums,
            chosen_variables: self.chosen_variables.clone(),
            calculation_order: self.calculation_order.clone(),
        })
    }
}

#[cfg(test)]
#[path = "cost_record_tests.rs"]
mod tests;
