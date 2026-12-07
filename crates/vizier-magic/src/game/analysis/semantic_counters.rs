//! Counter facts retain the production bag and validation rules. Zero entries
//! are invalid rather than a substitute for absence; no current board is read.
use super::SimulationError;
use crate::state::CounterBag;

pub(super) fn export(counters: &CounterBag) -> Result<CounterBag, SimulationError> {
    if counters.len() > 1024 {
        return Err(SimulationError::WorkBudget);
    }
    crate::state::validate_counter_bag(counters)
        .map_err(|_| SimulationError::InvalidObservation)?;
    Ok(counters.clone())
}
