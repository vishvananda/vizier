//! Captured characteristics contain public content identities and a controller,
//! not object lineage or private effect provenance. Preserve their stored values;
//! deriving them again from the current board would erase historical information.
use super::SimulationError;
use crate::MagicEngine;
use crate::state::CurrentCharacteristics;

pub(super) fn export(
    engine: &MagicEngine,
    value: &CurrentCharacteristics,
) -> Result<CurrentCharacteristics, SimulationError> {
    // Bound all variable-length collections before validation or cloning. Counts
    // include all entries before checking uniqueness; nothing is deduped.
    let count = [
        value.type_line.supertypes.len(),
        value.type_line.card_types.len(),
        value.type_line.subtypes.len(),
        value.abilities.len(),
        value.keywords.len(),
        value.text_substitutions.len(),
        value.mana_replacements.len(),
        value.landwalk_land_types.len(),
        value.landwalk_snow_land_types.len(),
    ]
    .into_iter()
    .fold(0usize, usize::saturating_add);
    if count > 1024 {
        return Err(SimulationError::WorkBudget);
    }
    crate::state::validate_characteristics(engine.pack.catalog(), value)
        .map_err(|_| SimulationError::IncompleteKnowledge)?;
    crate::state::validate_snapshot_characteristics(value, |player| {
        engine.rules_query().player(player).is_some()
    })
    .map_err(|_| SimulationError::IncompleteKnowledge)?;
    Ok(value.clone())
}
