use vizier_magic::{MagicEngine, PendingTargetDecision};

use super::{ActionStatus, ComplianceError, Driver, proto};

impl Driver {
    pub(super) fn suspend_for_committed_choice(
        &mut self,
        engine: &MagicEngine,
        next: Option<&proto::action::Kind>,
    ) -> Result<bool, ComplianceError> {
        Ok(self.suspend_for_committed_target_choice(engine, next)?
            || self.suspend_for_committed_object_choice(engine, next)?
            || self.suspend_for_committed_object_group(engine, next)?
            || self.suspend_for_committed_proliferate(engine, next)?
            || self.suspend_for_committed_venture(engine, next)?)
    }

    fn suspend_for_committed_proliferate(
        &mut self,
        engine: &MagicEngine,
        next: Option<&proto::action::Kind>,
    ) -> Result<bool, ComplianceError> {
        let Some(choice) = engine.pending_proliferate_decision() else {
            return Ok(false);
        };
        if !matches!(next, Some(proto::action::Kind::Choose(_))) {
            return Err(ComplianceError::invalid(
                "committed command opened proliferate with no following choice action",
            ));
        }
        self.pending_proliferate = Some(choice);
        Ok(true)
    }

    fn suspend_for_committed_object_group(
        &mut self,
        engine: &MagicEngine,
        next: Option<&proto::action::Kind>,
    ) -> Result<bool, ComplianceError> {
        let Some(choice) = engine.pending_object_group_decision() else {
            return Ok(false);
        };
        if !matches!(next, Some(proto::action::Kind::Choose(_))) {
            return Err(ComplianceError::invalid(
                "committed command opened an object group with no following choice action",
            ));
        }
        self.pending_object_group = Some(choice);
        Ok(true)
    }

    pub(super) fn defer_trigger_target(
        &mut self,
        decision: PendingTargetDecision,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        if !matches!(next, Some(proto::action::Kind::Choose(_))) {
            return Err(ComplianceError::invalid(
                "cast opened a triggered target choice with no following choice action",
            ));
        }
        self.pending_target_choice = Some(decision);
        Ok(ActionStatus::Suspended)
    }

    pub(super) fn defer_pending_trigger_target(
        &mut self,
        engine: &MagicEngine,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let Some(decision) = engine.pending_target_decision() else {
            return Ok(ActionStatus::Committed);
        };
        self.defer_trigger_target(decision, next)
    }
}
