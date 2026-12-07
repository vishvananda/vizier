use vizier_content_magic::{BasicLandType, DefinitionCatalog, TypeLine};
use vizier_core::{CheckedI64, ObjectId};

use super::{CharacteristicError, CharacteristicRules, derive_before_power_toughness};
use crate::state::{MagicState, ObjectRole};

/// The basic land types present on a land, including types gained by effects.
/// A land with several basic types contributes each type once to domain.
fn basic_land_type_mask(catalog: &DefinitionCatalog, type_line: &TypeLine) -> u8 {
    let Some(land) = catalog.registries.card_types.id_for("Land") else {
        return 0;
    };
    if !type_line.card_types.contains(&land) {
        return 0;
    }
    [
        BasicLandType::Plains,
        BasicLandType::Island,
        BasicLandType::Swamp,
        BasicLandType::Mountain,
        BasicLandType::Forest,
    ]
    .into_iter()
    .filter(|kind| {
        catalog
            .registries
            .subtypes
            .id_for(kind.oracle_name())
            .is_some_and(|subtype| type_line.subtypes.contains(&subtype))
    })
    .fold(0, |mask, kind| mask | kind.runtime_bit())
}

pub(crate) fn count_for_source(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<CheckedI64, CharacteristicError> {
    let source_state = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    let source_game = source_state.game;
    let source_controller = derive_before_power_toughness(state, catalog, rules, source)?
        .controller
        .or_else(|| super::card_owner(state, source))
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    count_for_player(state, catalog, rules, source_game, source_controller)
}

pub(crate) fn count_for_player(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    game: crate::state::GameInstanceId,
    player: vizier_core::PlayerId,
) -> Result<CheckedI64, CharacteristicError> {
    let mut mask = 0_u8;
    for (object, candidate) in state.objects().iter() {
        if candidate.game != game {
            continue;
        }
        let ObjectRole::Permanent(permanent) = &candidate.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = derive_before_power_toughness(state, catalog, rules, object)?;
        if current.controller == Some(player) {
            mask |= basic_land_type_mask(catalog, &current.type_line);
        }
    }
    Ok(CheckedI64::new(i64::from(mask.count_ones())))
}
