use super::{
    CharacteristicError, CharacteristicRules, CurrentCharacteristics, derive_before_power_toughness,
};
use crate::state::{MagicState, ObjectRole, ZoneKind};
use vizier_content_magic::{AbilityKind, DefinitionCatalog};
use vizier_core::ObjectId;

pub(super) fn apply_land(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    current: &mut CurrentCharacteristics,
) -> Result<bool, CharacteristicError> {
    let source_state = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    let game = state
        .instances
        .get(source_state.game)
        .ok_or(CharacteristicError::UnknownObject)?;
    let land = catalog
        .registries
        .card_types
        .id_for("Land")
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    let mut changed = false;
    for (candidate_id, candidate_state) in state.objects().iter() {
        if candidate_state.game != source_state.game
            || !matches!(candidate_state.role, ObjectRole::ZoneCard)
        {
            continue;
        }
        let region = game
            .regions
            .get(candidate_state.location.region)
            .ok_or(CharacteristicError::UnknownObject)?;
        if region.kind != ZoneKind::Graveyard {
            continue;
        }
        let candidate = derive_before_power_toughness(state, catalog, rules, candidate_id)?;
        if !candidate.type_line.card_types.contains(&land) {
            continue;
        }
        for ability_id in candidate.abilities {
            let definition = catalog
                .ability(ability_id)
                .ok_or(CharacteristicError::UnknownAbility)?;
            changed |=
                insert_activated_ability(&mut current.abilities, ability_id, definition.kind);
        }
    }
    Ok(changed)
}

fn insert_activated_ability<T: Copy + Ord>(
    abilities: &mut vizier_content_magic::TypeList<T>,
    ability: T,
    kind: AbilityKind,
) -> bool {
    if kind != AbilityKind::Activated {
        return false;
    }
    match abilities.binary_search(&ability) {
        Ok(_) => false,
        Err(index) => {
            abilities.insert(index, ability);
            true
        }
    }
}

use super::super::derive_characteristics_shared;
use vizier_content_magic::AbilityDefId;

pub(super) fn apply_creature(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
) -> Result<bool, CharacteristicError> {
    let mut changed = false;
    visit_creature_abilities(state, catalog, rules, object, |_, ability| {
        current.abilities.push(ability);
        changed = true;
    })?;
    if changed {
        current.abilities.sort_unstable();
    }
    Ok(changed)
}

pub(super) fn visit_creature_abilities(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    mut visit: impl FnMut(ObjectId, AbilityDefId),
) -> Result<(), CharacteristicError> {
    let source_game = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    for (candidate_id, candidate_state) in state.objects().iter() {
        if candidate_state.game != source_game
            || !matches!(&candidate_state.role, ObjectRole::ZoneCard)
            || state
                .instances
                .get(source_game)
                .and_then(|game| game.regions.get(candidate_state.location.region))
                .is_none_or(|region| region.kind != ZoneKind::Graveyard)
        {
            continue;
        }
        let candidate = derive_before_power_toughness(state, catalog, rules, candidate_id)?;
        if !candidate.type_line.card_types.contains(&creature) {
            continue;
        }
        let candidate = derive_characteristics_shared(state, catalog, rules, candidate_id)?;
        for ability in candidate
            .abilities
            .iter()
            .filter_map(|id| catalog.ability(*id))
        {
            if ability.kind == AbilityKind::Activated {
                visit(candidate_id, ability.id);
            }
        }
    }
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
fn append_activated_abilities(
    current: &mut vizier_content_magic::TypeList<AbilityDefId>,
    candidates: impl IntoIterator<Item = (AbilityDefId, AbilityKind)>,
) -> bool {
    let mut changed = false;
    for (ability, kind) in candidates {
        if kind == AbilityKind::Activated {
            current.push(ability);
            changed = true;
        }
    }
    if changed {
        current.sort_unstable();
    }
    changed
}

#[cfg(feature = "test-support")]
pub(super) fn assert_copy_filter_contract() {
    tests::copies_each_activated_ability_instance();
}

#[cfg(any(test, feature = "test-support"))]
#[path = "static_contribution_graveyard_abilities_tests.rs"]
mod tests;
