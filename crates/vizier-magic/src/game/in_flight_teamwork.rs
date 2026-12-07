//! Optional cost elections use the shared payment cursor and revision fence.
use super::{EngineFault, InFlightAction, InFlightStage};

impl InFlightAction {
    pub(crate) fn record_teamwork(&mut self) -> Result<(), EngineFault> {
        let InFlightStage::Payment(choices) = &mut self.stage else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if choices.teamwork_paid != crate::state::TeamworkPayment::Unpaid
            || !choices.ordered_objects.is_empty()
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        choices.teamwork_paid = true.into();
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }
}

#[cfg(test)]
#[path = "in_flight_teamwork_tests.rs"]
pub(super) mod tests;
