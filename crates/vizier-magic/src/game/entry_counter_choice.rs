//! The counters that a permanent's controller chose for its entry (rules
//! 122.1b and 614.1c). The choice is one entry integer, with the answer of
//! each instance of riot in its low part (rule 702.136b).
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use super::EngineFault;
use crate::CardPack;
use crate::state::{CounterKindId, DesignationState, GameInt, TypedValue};
use vizier_content_magic::AbilityDefId;
use vizier_content_magic::entry_counter_choice::{CHOICE_SLOT, EntryCounterChoice, decode};

pub(crate) fn declaration_for_entry(
    pack: &CardPack,
    abilities: &[AbilityDefId],
    escaped: bool,
) -> Option<EntryCounterChoice> {
    abilities
        .iter()
        .filter_map(|id| pack.catalog().ability(*id))
        .filter(|ability| match ability.programs.condition {
            None => true,
            Some(id) => {
                escaped
                    && pack.catalog().program(id).is_some_and(
                        vizier_content_magic::escaped_entry_condition::escaped_entry_condition,
                    )
            }
        })
        .filter_map(|ability| ability.programs.replacement)
        .filter_map(|id| pack.catalog().program(id))
        .find_map(|program| decode(program).ok().flatten())
}

/// Put the chosen counters on the entrant and record the riot answer, before
/// riot reads it.
pub(super) fn apply_for_entry(
    pack: &CardPack,
    abilities: &[AbilityDefId],
    riot_instances: u32,
    designations: &mut Vec<DesignationState>,
    counters: &mut BTreeMap<CounterKindId, GameInt>,
    escaped: bool,
) -> Result<(), EngineFault> {
    let Some(choice) = declaration_for_entry(pack, abilities, escaped) else {
        return Ok(());
    };
    let answered = designations
        .iter()
        .find(|value| {
            value.kind == crate::state::CHOSEN_INTEGER_DESIGNATION && value.slot == CHOICE_SLOT
        })
        .ok_or(EngineFault::InvalidInFlightChoices)?
        .clone();
    let TypedValue::Integer(value) = answered.value else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let declared = choice.declaration(riot_instances);
    if !(declared.minimum..=declared.maximum).contains(&value.get()) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let low = i64::from(riot_instances) + 1;
    let selection =
        u32::try_from(value.get() / low).map_err(|_| EngineFault::InvalidInFlightChoices)?;
    for kind in choice.chosen(selection) {
        let count = counters
            .entry(super::source_counter::kind_id(kind))
            .or_insert(GameInt::ZERO);
        *count = count
            .checked_add(GameInt::new(1))
            .map_err(|_| EngineFault::ProgramEvaluation)?;
    }
    if riot_instances > 0 {
        let id = designations
            .iter()
            .map(|designation| designation.id.0)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(EngineFault::ProgramEvaluation)?;
        designations.push(DesignationState {
            id: crate::state::DesignationOccurrenceId(id),
            slot: vizier_content_magic::riot::COUNTER_CHOICE_SLOT,
            value: TypedValue::Integer(GameInt::new(value.get() % low)),
            ..answered
        });
    }
    Ok(())
}
