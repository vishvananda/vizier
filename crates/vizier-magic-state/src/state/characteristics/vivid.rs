//! Vivid reads current colors and controllers before the power/toughness layer.
use super::{CharacteristicError, CharacteristicRules, derive_before_power_toughness};
use crate::state::{MagicState, ObjectRole};
use vizier_content_magic::{ColorSet, DefinitionCatalog};
use vizier_core::{ObjectId, PlayerId};

pub fn colors_for_source(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<ColorSet, CharacteristicError> {
    filtered_colors_for_source(state, catalog, rules, source, |_| true)
}

pub(super) fn filtered_colors_for_source(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    include: impl Fn(ColorSet) -> bool,
) -> Result<ColorSet, CharacteristicError> {
    let object = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    let controller = derive_before_power_toughness(state, catalog, rules, source)?
        .controller
        .or_else(|| super::card_owner(state, source))
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    filtered_colors_for_player(state, catalog, rules, object.game, controller, include)
}

pub fn colors_for_player(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    game: crate::state::GameInstanceId,
    controller: PlayerId,
) -> Result<ColorSet, CharacteristicError> {
    filtered_colors_for_player(state, catalog, rules, game, controller, |_| true)
}

fn filtered_colors_for_player(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    game: crate::state::GameInstanceId,
    controller: PlayerId,
    include: impl Fn(ColorSet) -> bool,
) -> Result<ColorSet, CharacteristicError> {
    let mut bits = 0;
    for (id, object) in state.objects().iter() {
        if object.game != game {
            continue;
        }
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = derive_before_power_toughness(state, catalog, rules, id)?;
        if current.controller == Some(controller) && include(current.colors) {
            bits |= current.colors.bits();
        }
    }
    ColorSet::from_bits(bits).map_err(|_| CharacteristicError::UnknownEffectSelector)
}
