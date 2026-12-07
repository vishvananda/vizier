//! Shared bounded work for provisional choices, payment parts and settlement.
use super::recipient_payment::validate_cost_queries;
use super::{
    PaymentPlanningLimits, PaymentPosition, PaymentTransition, SimulationAction, SimulationError,
};
use crate::bot_search::Deadline;

pub(super) struct Budget {
    pub(super) limits: PaymentPlanningLimits,
    pub(super) nodes: u32,
    pub(super) work: u64,
    pub(super) truncated: bool,
}

impl Budget {
    /// Stages one payment part from a prefix whose cost queries were checked
    /// before its actions were enumerated.
    pub(super) fn stage(
        &mut self,
        position: &PaymentPosition,
        action: &SimulationAction,
    ) -> Result<Option<PaymentPosition>, SimulationError> {
        if self.nodes >= self.limits.nodes || self.limits.deadline.is_some_and(Deadline::passed) {
            self.truncated = true;
            return Ok(None);
        }
        self.nodes += 1;
        position.staged(action)
    }

    /// Bound each cost quote by the remaining allowance and charge actual
    /// journal work. This private result ranks one payment; it is not a
    /// completed command or a resumable search/checkpoint state. Like staging,
    /// this starts from a prefix checked before its actions were enumerated.
    pub(super) fn resolution_mana_costs(
        &mut self,
        position: &PaymentPosition,
    ) -> Result<Option<PaymentPosition>, SimulationError> {
        let remaining =
            u32::try_from(self.limits.max_rules_work.saturating_sub(self.work)).unwrap_or(u32::MAX);
        let allowance = self.limits.work_per_transition.min(remaining);
        if self.nodes >= self.limits.nodes
            || allowance == 0
            || self.limits.deadline.is_some_and(Deadline::passed)
        {
            self.truncated = true;
            return Ok(None);
        }
        self.nodes += 1;
        let (state, work_used, _) = match position
            .engine()
            .preview_paid_resolution_mana_costs(allowance)
        {
            Err(SimulationError::WorkBudget) => {
                self.work += u64::from(allowance);
                self.truncated = true;
                return Ok(None);
            }
            result => result?,
        };
        self.work += u64::from(work_used);
        let mut next = position.clone();
        next.engine_mut().state = state;
        next.engine_mut().in_flight = None;
        next.engine().validate_cost_query_regions()?;
        validate_cost_queries(&next, self.limits.outcome_scope)?;
        Ok(Some(next))
    }

    pub(super) fn step(
        &mut self,
        position: &PaymentPosition,
        action: &SimulationAction,
    ) -> Result<Option<PaymentPosition>, SimulationError> {
        if self.nodes >= self.limits.nodes
            || self.work >= self.limits.max_rules_work
            || self.limits.deadline.is_some_and(Deadline::passed)
        {
            self.truncated = true;
            return Ok(None);
        }
        self.nodes += 1;
        validate_cost_queries(position, self.limits.outcome_scope)?;
        let remaining =
            u32::try_from(self.limits.max_rules_work.saturating_sub(self.work)).unwrap_or(u32::MAX);
        match position.fork_after(action, self.limits.work_per_transition.min(remaining))? {
            PaymentTransition::Complete {
                position,
                work_used,
                ..
            } => {
                self.work += u64::from(work_used);
                validate_cost_queries(&position, self.limits.outcome_scope)?;
                Ok(Some(position))
            }
            PaymentTransition::WorkLimit { work_used }
            | PaymentTransition::Illegal { work_used } => {
                self.work += u64::from(work_used);
                self.truncated = true;
                Ok(None)
            }
        }
    }
}
