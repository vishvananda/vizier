//! A fixed receipt is one bounded collection, even though a trigger
//! carries one public reference per member. No choices are enumerated.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{SemanticTriggerCapture, SimulationError};
use crate::state::{Color, TypedValue};
use vizier_content_magic::{AbilityDefId, DefinitionCatalog, created_departure, delayed_arrivals};

/// This checks only the resource bound. The ordinary trigger schema,
/// visibility and local object binding checks still apply to every size.
fn budget(
    catalog: &DefinitionCatalog,
    definition: AbilityDefId,
    count: usize,
    valid_set: impl FnOnce() -> bool,
) -> Result<(), SimulationError> {
    if count <= crate::MAX_ENUMERATED_OBJECT_POSITIONS {
        return Ok(());
    }
    if count > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || !catalog.ability(definition).is_some_and(|child| {
            delayed_arrivals::producer(catalog, child).is_some()
                || created_departure::producer(catalog, child).is_some()
        })
    {
        return Err(SimulationError::WorkBudget);
    }
    if !valid_set() {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

/// Checked before disclosure and again after binding to the local root.
/// Distinct graph references cannot collapse onto one local object.
pub(super) fn native(
    catalog: &DefinitionCatalog,
    definition: AbilityDefId,
    captured: &[TypedValue],
) -> Result<(), SimulationError> {
    budget(catalog, definition, captured.len(), || {
        crate::game::schedule::arrivals::valid(captured)
    })
}

/// Reject malformed groups before invoking any recipient object binder.
pub(super) fn recipient(
    catalog: &DefinitionCatalog,
    definition: AbilityDefId,
    captured: &[SemanticTriggerCapture],
    words: &[Color],
) -> Result<(), SimulationError> {
    budget(catalog, definition, captured.len(), || {
        let mut seen = std::collections::BTreeSet::new();
        words.is_empty()
            && captured.iter().all(|capture| match capture {
                SemanticTriggerCapture::Object(object) => seen.insert(object),
                SemanticTriggerCapture::UnusedObject
                | SemanticTriggerCapture::Player(_)
                | SemanticTriggerCapture::Integer(_)
                | SemanticTriggerCapture::BasicLandType(_)
                | SemanticTriggerCapture::Rule(_) => false,
            })
    })
}

#[cfg(test)]
#[path = "semantic_trigger_groups_tests.rs"]
mod tests;
