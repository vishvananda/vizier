//! Settle a payment result or retain the next explicitly scripted choice.
use super::{
    ActionStatus, ComplianceError, Driver, MagicEngine, MagicOutcome, outcome_status, proto,
};
impl Driver {
    pub(in crate::execute) fn finish_payment_action(
        &mut self,
        engine: &mut MagicEngine,
        outcome: MagicOutcome,
        settles_spell: bool,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        if matches!(next, Some(proto::action::Kind::Concede(_))) {
            return self.primitive_outcome(outcome);
        }
        if let MagicOutcome::SuspendedPayment(next) = outcome {
            self.pending_payment = Some(next);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedVariables(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "payment suspended for a variable choice with no following choice action",
                ));
            }
            self.pending_variables = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedDamageOrder(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "payment suspended for damage replacement with no following choice action",
                ));
            }
            self.pending_damage_order = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedObjectChoice(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "payment suspended for an object choice with no following choice action",
                ));
            }
            self.pending_object_choice = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedValueChoice(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "payment suspended for a value choice with no following choice action",
                ));
            }
            self.pending_value = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::Suspended(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "payment suspended for a player choice with no following choice action",
                ));
            }
            self.pending_target_choice = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedModes(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "payment suspended for a mode choice with no following choice action",
                ));
            }
            self.pending_modes = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, MagicOutcome::Committed(_))
            && (Self::requires_trigger_order_action(engine, next)?
                || self.suspend_for_committed_choice(engine, next)?)
        {
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, MagicOutcome::Committed(_))
            && let Some(choice) = engine.pending_value_decision()
        {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "payment committed a value choice with no following choice action",
                ));
            }
            self.pending_value = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)) {
            return self.capture_extended_choice(outcome, next);
        }
        let status = outcome_status(&outcome)?;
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
