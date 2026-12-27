//! Settle CR 702.98a before an entering object's triggers can observe it.
use super::EngineFault;
use crate::state::{CounterKindId, DesignationState, GameInt, TypedValue};
use std::collections::BTreeMap;

/// Put the counter that the entrant's controller chose. The choice is absent
/// when the choice of riot took its place, which declines the counter.
pub(super) fn apply_entry(
    designations: &[DesignationState],
    counters: &mut BTreeMap<CounterKindId, GameInt>,
) -> Result<(), EngineFault> {
    let Some(choice) = designations.iter().find(|value| {
        value.kind == crate::state::CHOSEN_INTEGER_DESIGNATION
            && value.slot == vizier_content_magic::unleash::CHOICE_SLOT
    }) else {
        return Ok(());
    };
    let TypedValue::Integer(amount) = choice.value else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    // The question bounds the number by the instances of unleash.
    if amount.get() < 0 {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if amount != GameInt::ZERO {
        let count = counters
            .entry(super::PLUS_ONE_PLUS_ONE_COUNTER)
            .or_insert(GameInt::ZERO);
        *count = count
            .checked_add(amount)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
    }
    Ok(())
}
