//! Bargain elections use the shared payment cursor and revision fence.
use super::{EngineFault, InFlightAction, InFlightStage};
impl InFlightAction {
    pub(crate) fn record_bargain(&mut self) -> Result<(), EngineFault> {
        let InFlightStage::Payment(choices) = &mut self.stage else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if choices.bargained.is_paid() || !choices.ordered_objects.is_empty() {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        choices.bargained = true.into();
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }
}

#[cfg(test)]
#[path = "bargain_tests.rs"]
pub(super) mod tests;
