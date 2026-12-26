//! Validate the arena slot and resolution program before committing an activation.
use super::{EngineFault, MagicEngine};
use crate::state::{StackChoices, ZoneChangeRequest};
use vizier_content_magic::{AbilityDefinition, ProgramId};
use vizier_core::ObjectId;

pub(super) fn prepare(
    engine: &MagicEngine,
    ability: &AbilityDefinition,
    choices: &StackChoices,
    cost_moves: &[Vec<ZoneChangeRequest>],
) -> Result<(ObjectId, ProgramId), EngineFault> {
    // The cost moves commit before the ability object exists.
    let extra = crate::state::extra_departures(&engine.state, engine.pack.catalog(), cost_moves)
        .map_err(|_| EngineFault::Arena)?;
    let objects = engine
        .state
        .objects()
        .next_ids_with_limit(extra + 1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?;
    let object = objects.get(extra).copied().ok_or(EngineFault::Arena)?;
    let program = super::activation_announcement::resolution_program(ability, choices)
        .ok_or(EngineFault::AbilityProgram)?;
    Ok((object, program))
}
