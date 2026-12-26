//! Historical costs reuse production records with recipient-local provenance.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::semantic_intrinsic_costs::IntrinsicSpellCosts;
use super::{SemanticObjectReference, SimulationError};
use crate::state::{FormatRuleId, LockedCost, PaymentRecord, RuleTag, RulesSource};
use std::collections::BTreeMap;
use vizier_core::EventSeq;

pub(super) struct PaymentEvents {
    latest: EventSeq,
    handles: BTreeMap<EventSeq, SemanticPaymentEvent>,
}

impl PaymentEvents {
    pub(super) fn new(latest: EventSeq) -> Self {
        Self {
            latest,
            handles: BTreeMap::new(),
        }
    }

    pub(super) fn bind(
        &mut self,
        event: EventSeq,
    ) -> Result<SemanticPaymentEvent, SimulationError> {
        if event > self.latest {
            return Err(SimulationError::InvalidObservation);
        }
        if let Some(handle) = self.handles.get(&event) {
            return Ok(*handle);
        }
        if self.handles.len() >= crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
            return Err(SimulationError::WorkBudget);
        }
        let handle = SemanticPaymentEvent(self.handles.len() as u64 + 1);
        self.handles.insert(event, handle);
        Ok(handle)
    }

    pub(super) fn ordered(self) -> Vec<SemanticPaymentEvent> {
        self.handles.into_values().collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticCostSource {
    Object(SemanticObjectReference),
    /// A resolved ability occurrence retained only through its LKI.
    Ability(super::SemanticAbilityHandle),
    Rule(RuleTag),
    Format(FormatRuleId),
}

/// Shared production events have shared handles. Only their relative order is
/// exported; private event counts and gaps never enter the reference graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticPaymentEvent(pub u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPaidCost {
    pub locked: Option<LockedCost<SemanticCostSource>>,
    pub payment: PaymentRecord<SemanticCostSource, SemanticPaymentEvent>,
}

pub(super) fn export(
    locked: Option<&LockedCost>,
    payment: &PaymentRecord,
    mut source: impl FnMut(&RulesSource) -> Result<SemanticCostSource, SimulationError>,
    event: impl FnMut(&EventSeq) -> Result<SemanticPaymentEvent, SimulationError>,
) -> Result<SemanticPaidCost, SimulationError> {
    validate(locked, payment)?;
    Ok(SemanticPaidCost {
        locked: locked
            .map(|cost| cost.try_map_sources(&mut source))
            .transpose()?,
        payment: payment.try_map_references(source, event)?,
    })
}

impl SemanticPaidCost {
    /// Rebind historical records into an independent engine. Callbacks must use
    /// its own objects and event anchors, preserving shared production/order
    /// relationships declared by the graph. Full state/content validation is
    /// still required before admission. This neither spends nor refunds resources.
    ///
    /// # Errors
    /// Rejects excessive or structurally invalid records and missing bindings.
    pub fn reconstruct(
        &self,
        mut source: impl FnMut(&SemanticCostSource) -> Result<RulesSource, SimulationError>,
        event: impl FnMut(&SemanticPaymentEvent) -> Result<EventSeq, SimulationError>,
    ) -> Result<(Option<LockedCost>, PaymentRecord), SimulationError> {
        validate(self.locked.as_ref(), &self.payment)?;
        Ok((
            self.locked
                .as_ref()
                .map(|cost| cost.try_map_sources(&mut source))
                .transpose()?,
            self.payment.try_map_references(source, event)?,
        ))
    }

    /// Printed spell-owned adjustments are locked before the spell moves to
    /// the stack. Only a proven adjustment kind may bind the public spell
    /// handle to its pre-cast witness; all other sources use the ordinary
    /// recipient binder.
    pub(super) fn reconstruct_spell_intrinsic(
        &self,
        self_source: SemanticCostSource,
        predecessor: &RulesSource,
        profile: IntrinsicSpellCosts,
        mut source: impl FnMut(&SemanticCostSource) -> Result<RulesSource, SimulationError>,
        event: impl FnMut(&SemanticPaymentEvent) -> Result<EventSeq, SimulationError>,
    ) -> Result<(Option<LockedCost>, PaymentRecord), SimulationError> {
        validate(self.locked.as_ref(), &self.payment)?;
        let cost = self
            .locked
            .as_ref()
            .map(|locked| {
                let mut other = locked.clone();
                let increases = std::mem::take(&mut other.increases);
                let reductions = std::mem::take(&mut other.reductions);
                let mut bound = other.try_map_sources(&mut source)?;
                let mut bind =
                    |adjustments: &[crate::state::CostAdjustment<SemanticCostSource>], allowed| {
                        adjustments
                            .iter()
                            .map(|adjustment| {
                                Ok(crate::state::CostAdjustment {
                                    source: if allowed
                                        && adjustment.amount > crate::state::GameInt::ZERO
                                        && adjustment.source == self_source
                                    {
                                        (*predecessor).clone()
                                    } else {
                                        source(&adjustment.source)?
                                    },
                                    amount: adjustment.amount,
                                })
                            })
                            .collect::<Result<Vec<_>, SimulationError>>()
                    };
                bound.increases = bind(&increases, profile.self_increase)?;
                bound.reductions = bind(&reductions, profile.self_reduction)?;
                Ok(bound)
            })
            .transpose()?;
        let payment = self.payment.try_map_references(source, event)?;
        Ok((cost, payment))
    }
}

pub(super) fn validate<S, E>(
    locked: Option<&LockedCost<S>>,
    payment: &PaymentRecord<S, E>,
) -> Result<(), SimulationError> {
    // Bound the combined nested record before cloning any field or binding any
    // source. These are the existing native candidate and variable limits.
    let limit = crate::MAX_ENUMERATED_OBJECT_CANDIDATES;
    let mut remaining = limit;
    let mut charge = |count: usize| {
        remaining = remaining
            .checked_sub(count)
            .ok_or(SimulationError::WorkBudget)?;
        Ok::<_, SimulationError>(())
    };
    charge(payment.payments.len())?;
    for entry in &payment.payments {
        charge(entry.riders.len())?;
        charge(entry.restrictions.len())?;
    }
    let Some(cost) = locked else {
        return if payment.payments.is_empty() {
            Ok(())
        } else {
            Err(SimulationError::IncompleteKnowledge)
        };
    };
    charge(cost.components.len())?;
    charge(cost.alternatives.len())?;
    charge(cost.additions.len())?;
    charge(cost.increases.len())?;
    charge(cost.reductions.len())?;
    charge(cost.minimums.len())?;
    charge(cost.calculation_order.len())?;
    charge(cost.chosen_variables.len())?;
    for alternative in &cost.alternatives {
        charge(alternative.components.len())?;
    }
    if cost.chosen_variables.len() > crate::MAX_ENUMERATED_DECISION_VARIABLES {
        return Err(SimulationError::WorkBudget);
    }
    crate::state::validate_locked_cost(cost, payment)
        .map_err(|_| SimulationError::InvalidObservation)
}

#[cfg(test)]
#[path = "semantic_costs_tests.rs"]
mod tests;
