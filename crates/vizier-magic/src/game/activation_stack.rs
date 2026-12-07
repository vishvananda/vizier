//! Validate the arena slot and resolution program before committing an activation.
use super::{EngineFault, MagicEngine};
use crate::state::StackChoices;
use vizier_content_magic::{AbilityDefinition, ProgramId};
use vizier_core::ObjectId;

pub(super) fn prepare(
    engine: &MagicEngine,
    ability: &AbilityDefinition,
    choices: &StackChoices,
) -> Result<(ObjectId, ProgramId), EngineFault> {
    let objects = engine
        .state
        .objects()
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?;
    let object = objects.first().copied().ok_or(EngineFault::Arena)?;
    let program = super::activation_announcement::resolution_program(ability, choices)
        .ok_or(EngineFault::AbilityProgram)?;
    Ok((object, program))
}
