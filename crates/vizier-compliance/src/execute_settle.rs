use super::{
    ActionStatus, ComplianceError, Driver, MAXIMUM_AUTOMATIC_COMMANDS, MagicCommand, MagicEngine,
    committed, primitive_outcome, proto,
};

impl Driver {
    pub(super) fn requires_trigger_order_action(
        engine: &MagicEngine,
        next: Option<&proto::action::Kind>,
    ) -> Result<bool, ComplianceError> {
        if engine.pending_trigger_order_decision().is_some() {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "cast settlement suspended for trigger ordering with no following choice action",
                ));
            }
            return Ok(true);
        }
        Ok(false)
    }

    /// Pass until the stack is empty or the engine waits for a choice.
    pub(super) fn settle_stack(&mut self, engine: &mut MagicEngine) -> Result<(), ComplianceError> {
        for _ in 0..MAXIMUM_AUTOMATIC_COMMANDS {
            if engine.open_decision().is_some() {
                return Ok(());
            }
            let view = crate::fixture_projection::rules_view(engine, engine.players()[0]);
            if view.stack.is_empty() {
                return Ok(());
            }
            let holder = view
                .priority
                .holder
                .ok_or_else(|| ComplianceError::fault("stack settlement has no priority holder"))?;
            let outcome = self.submit_new(engine, holder, MagicCommand::PassPriority)?;
            if matches!(primitive_outcome(&outcome)?, ActionStatus::Suspended) {
                return Ok(());
            }
            committed(&outcome)?;
        }
        Err(ComplianceError::fault(
            "stack settlement exceeded the automatic command limit",
        ))
    }
}
