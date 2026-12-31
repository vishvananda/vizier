//! The ordinary derivation's base is final when every modifying family is absent.
use super::{CharacteristicError, CharacteristicQuery, CurrentCharacteristics};
use crate::state::{ObjectRole, ObjectState};
use vizier_content_magic::AbilityKind;

fn has_static_ability(query: &CharacteristicQuery<'_>, current: &CurrentCharacteristics) -> bool {
    current.abilities.iter().any(|id| {
        query
            .catalog
            .ability(*id)
            .is_none_or(|ability| ability.kind == AbilityKind::Static)
    })
}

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
        || has_static_ability(query, current)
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

/// Fast path for a static-free battlefield whose only static characteristic
/// contributions are unconditional Layer-7 power/toughness anthems (such as
/// Crusade). Applies matching anthems straight onto `current` without entering
/// `derive_modified_layers` or `matching_static_contributions`.
pub(super) fn try_apply_layer7_anthems(
    query: &CharacteristicQuery<'_>,
    object: &ObjectState,
    include_turn_effects: bool,
    current: &mut CurrentCharacteristics,
) -> Result<bool, CharacteristicError> {
    if !object.counters.is_empty()
        || object
            .designations
            .iter()
            .any(|d| !query.rules.history_only(d.kind))
        || object
            .representation
            .card_like()
            .is_none_or(|card| card.face.cast_method.is_some())
        || !query.state.relations().is_empty()
        // The battlefield index cannot rule out a card defining its own
        // power and toughness in another zone, including on the stack.
        || (!matches!(object.role, ObjectRole::Permanent(_)) && has_static_ability(query, current))
    {
        return Ok(false);
    }
    let Some(pt_effects) =
        crate::state::summarize_pure_layer7_pt_effects(query.state, object.game, query.rules)
    else {
        return Ok(false);
    };
    let Some(applied) = query.state.with_layer7_anthems(
        object.game,
        query.catalog,
        query.rules,
        |anthems| -> Result<(), CharacteristicError> {
            if !anthems.is_empty() || !pt_effects.is_empty() {
                super::note_read(super::MemoReads::STRUCTURE);
            }
            let ObjectRole::Permanent(permanent) = &object.role else {
                return Ok(());
            };
            if permanent.phased_out {
                return Ok(());
            }
            let (Some(mut power), Some(mut toughness)) = (current.power, current.toughness) else {
                return Ok(());
            };
            let controller = current.controller.unwrap_or(permanent.base_controller);
            for anthem in anthems {
                if anthem.matches(object.id, controller, &current.type_line, current.colors) {
                    power = power
                        .checked_add(vizier_core::CheckedI64::new(anthem.dp))
                        .map_err(|_| CharacteristicError::NumericOverflow)?;
                    toughness = toughness
                        .checked_add(vizier_core::CheckedI64::new(anthem.dt))
                        .map_err(|_| CharacteristicError::NumericOverflow)?;
                }
            }
            for eff in &pt_effects {
                if eff.target == object.id && (include_turn_effects || !eff.until_end_of_turn) {
                    power = power
                        .checked_add(vizier_core::CheckedI64::new(eff.dp))
                        .map_err(|_| CharacteristicError::NumericOverflow)?;
                    toughness = toughness
                        .checked_add(vizier_core::CheckedI64::new(eff.dt))
                        .map_err(|_| CharacteristicError::NumericOverflow)?;
                }
            }
            current.power = Some(power);
            current.toughness = Some(toughness);
            Ok(())
        },
    ) else {
        return Ok(false);
    };
    applied?;
    Ok(true)
}
