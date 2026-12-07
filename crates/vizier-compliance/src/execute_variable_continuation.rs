//! An entry integer answer may commit a boundary that opens a trigger's targets.
use super::{ActionStatus, ComplianceError, Driver, proto};
use vizier_magic::{MagicEngine, MagicOutcome};
impl Driver {
    pub(super) fn variable_choice_outcome(
        &mut self,
        engine: &MagicEngine,
        outcome: MagicOutcome,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        if matches!(outcome, MagicOutcome::Committed(_)) {
            return self.defer_pending_trigger_target(engine, next);
        }
        self.value_choice_outcome(outcome, next)
    }
}

#[cfg(test)]
#[path = "execute_tribute_tests.rs"]
pub(super) mod tests;
