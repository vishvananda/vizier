//! Boolean support of the same hidden allocation constraints, without RNG,
//! binomial rows or retained prefix layers. Root conditioning shares its
//! remaining work with the composition proposal owner.
use super::{MAX_STATES, Prepared, State};
use crate::recipient::knowledge::ZoneKnowledge;
use crate::{SemanticHiddenRights, SimulationError};
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::CardDefId;

pub(in super::super) fn hidden_zone_allocation_support(
    pool: &BTreeMap<CardDefId, u32>,
    library: &ZoneKnowledge,
    hand: &ZoneKnowledge,
    rights: &SemanticHiddenRights,
    work: &mut u32,
) -> Result<bool, SimulationError> {
    let preparation = pool.len()
        + library.record().minimum.len()
        + hand.record().minimum.len()
        + library.record().positions.len()
        + hand.record().positions.len()
        + rights.library_positions.len()
        + rights.library_members.len()
        + rights.hand_members.len()
        + 1;
    charge(
        work,
        u32::try_from(preparation).map_err(|_| SimulationError::WorkBudget)?,
    )?;
    let prepared = match Prepared::prepare(pool, library.record(), hand.record(), rights, false) {
        Ok(prepared) => prepared,
        Err(SimulationError::InvalidObservation | SimulationError::IncompleteKnowledge) => {
            return Ok(false);
        }
        Err(error) => return Err(error),
    };
    if prepared.splits.iter().all(|split| {
        split.minimum == 0
            && split.maximum == split.count
            && split.hand_memory <= split.hand_fixed
            && split.library_memory <= split.library_fixed
    }) {
        return Ok(true);
    }
    let suffix = prepared.suffix_bounds();
    let mut layer = BTreeSet::from([State::default()]);
    let mut states = 1;
    for (index, split) in prepared.splits.iter().enumerate() {
        let mut next = BTreeSet::new();
        for state in &layer {
            charge(work, 1)?;
            for hand in prepared
                .hand_range(split, *state, suffix[index + 1])
                .into_iter()
                .flatten()
            {
                charge(work, 1)?;
                let candidate = split.advance(*state, hand);
                if prepared.permits(candidate) {
                    next.insert(candidate);
                }
            }
        }
        states += next.len();
        if states > MAX_STATES {
            return Err(SimulationError::WorkBudget);
        }
        if next.is_empty() {
            return Ok(false);
        }
        layer = next;
    }
    Ok(layer.iter().any(|state| state.hand == prepared.hand_count))
}

fn charge(work: &mut u32, amount: u32) -> Result<(), SimulationError> {
    *work = work
        .checked_sub(amount)
        .ok_or(SimulationError::WorkBudget)?;
    Ok(())
}
