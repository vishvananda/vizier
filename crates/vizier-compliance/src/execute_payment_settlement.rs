//! Settle a payment result or retain the next explicitly scripted choice.
use super::{ActionStatus, ComplianceError, Driver, MagicEngine, MagicOutcome, proto};
use crate::execute::{primitive_outcome, waiting};
impl Driver {
    pub(in crate::execute) fn finish_payment_action(
        &mut self,
        engine: &mut MagicEngine,
        outcome: &MagicOutcome,
        settles_spell: bool,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        if matches!(next, Some(proto::action::Kind::Concede(_))) {
            return primitive_outcome(outcome);
        }
        if matches!(outcome, MagicOutcome::Committed(_))
            && Self::requires_trigger_order_action(engine, next)?
        {
            return Ok(ActionStatus::Suspended);
        }
        let status = waiting(engine, outcome, next)?;
        if settles_spell {
            match &status {
                ActionStatus::Committed => {
                    self.settle_after_payment = false;
                    self.settle_stack(engine)?;
                }
                ActionStatus::Cancelled => self.settle_after_payment = false,
                ActionStatus::Suspended | ActionStatus::Rejected(_) => {}
            }
        }
        Ok(status)
    }
}
