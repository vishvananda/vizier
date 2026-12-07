//! Settle CR 702.136 before an entering object's triggers can observe it.
use super::EngineFault;
use crate::state::{DesignationState, GameInt, TypedValue};
use std::collections::BTreeMap;
pub(super) fn apply_entry(
    instances: u32,
    designations: &mut Vec<DesignationState>,
    counters: &mut BTreeMap<crate::state::CounterKindId, GameInt>,
) -> Result<(), EngineFault> {
    if instances == 0 {
        return Ok(());
    }
    let choice = designations
        .iter()
        .find(|value| {
            value.kind == crate::state::CHOSEN_INTEGER_DESIGNATION
                && value.slot == vizier_content_magic::riot::COUNTER_CHOICE_SLOT
        })
        .ok_or(EngineFault::InvalidInFlightChoices)?
        .clone();
    let TypedValue::Integer(amount) = choice.value else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if !(0..=i64::from(instances)).contains(&amount.get()) {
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
    if amount.get() < i64::from(instances) {
        let id = designations
            .iter()
            .map(|d| d.id.0)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(EngineFault::ProgramEvaluation)?;
        designations.push(DesignationState {
            id: crate::state::DesignationOccurrenceId(id),
            kind: crate::state::RIOT_HASTE_DESIGNATION,
            slot: 0,
            value: TypedValue::Bool(true),
            source: crate::state::RulesSource::Rule(crate::state::RuleTag(702_136)),
            ..choice
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "riot_tests.rs"]
pub(crate) mod tests;
