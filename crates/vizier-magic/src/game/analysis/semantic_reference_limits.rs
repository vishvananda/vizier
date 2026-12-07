//! Bounds and visibility checks shared by recipient announcement references.

use super::SimulationError;
use crate::state::StackChoices;

pub(super) fn validate_size(
    choices: &StackChoices,
    ordered_permitted: bool,
) -> Result<(), SimulationError> {
    if choices.target_groups.len() > crate::MAX_ENUMERATED_TARGET_GROUPS
        || choices
            .target_groups
            .iter()
            .map(|group| group.targets.len())
            .fold(0usize, usize::saturating_add)
            > crate::MAX_ENUMERATED_TARGET_POSITIONS
        || choices.ordered_objects.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
    {
        return Err(SimulationError::WorkBudget);
    }
    // An object being visible does not make its selection public. The caller
    // proves permission for the chooser or a rule-specific public prefix.
    if !choices.ordered_objects.is_empty() && !ordered_permitted {
        return Err(SimulationError::IncompleteKnowledge);
    }
    Ok(())
}
