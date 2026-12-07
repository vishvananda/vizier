use super::{ActionStatus, ComplianceError, Driver, proto};

impl Driver {
    pub(super) fn defer_cast_group(
        &mut self,
        choice: vizier_magic::PendingObjectGroupDecision,
        hold: bool,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        if !matches!(
            next,
            Some(proto::action::Kind::Choose(_) | proto::action::Kind::CancelDecision(_))
        ) {
            return Err(ComplianceError::invalid(
                "cast opened an object group with no following choice action",
            ));
        }
        self.pending_object_group = Some(choice);
        self.settle_after_payment = !hold;
        Ok(ActionStatus::Suspended)
    }
}
