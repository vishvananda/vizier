//! The ordinary derivation's base is final when every modifying family is absent.
use super::{CharacteristicError, CharacteristicQuery, CurrentCharacteristics};
use crate::state::{ObjectRole, ObjectState};
use vizier_content_magic::AbilityKind;

pub(super) fn applies(
    query: &CharacteristicQuery<'_>,
    object: &ObjectState,
    current: &CurrentCharacteristics,
) -> Result<bool, CharacteristicError> {
    // Counters/designations include keyword counters, suspect and riot.
    // Cast markers include suspend and bestow; attachments include reconfigure.
    // Reject all effects, including query effects and captured ability grants.
    if !object.counters.is_empty()
        || object
            .designations
            .iter()
            .any(|d| !query.rules.history_only(d.kind))
        || object
            .representation
            .card_like()
            .is_none_or(|card| card.face.cast_method.is_some())
        || !query.state.effects().is_empty()
        || !query.state.relations().is_empty()
        || current.abilities.iter().any(|id| {
            query
                .catalog
                .ability(*id)
                .is_none_or(|ability| ability.kind == AbilityKind::Static)
        })
    {
        return Ok(false);
    }
    // Base derivation already handled copiable values, basic land mana, faces,
    // and object-local ability filtering. No layer can now modify that result.
    // Only the sources that reach beyond the permanents can modify a spell
    // or a card outside the battlefield.
    if matches!(object.role, ObjectRole::ZoneCard | ObjectRole::Spell(_))
        && query
            .state
            .has_no_static_zone_sources(object.game, query.catalog, query.rules)?
    {
        return Ok(true);
    }
    query
        .state
        .has_no_static_characteristic_sources(object.game, query.catalog, query.rules)
}
