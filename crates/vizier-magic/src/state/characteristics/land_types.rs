//! Basic-land type and word changes in characteristic derivation.
use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, BasicLandType, DefinitionCatalog, KeywordAbilityId, SubtypeId,
};

use super::{CharacteristicRules, CurrentCharacteristics, TextWordSubstitution};

pub(crate) fn substitute_basic_land_type(
    mut land_type: BasicLandType,
    substitutions: &[TextWordSubstitution],
) -> BasicLandType {
    for &substitution in substitutions {
        if let TextWordSubstitution::BasicLandType { from, to } = substitution
            && land_type == from
        {
            land_type = to;
        }
    }
    land_type
}

pub(crate) fn substitute_landwalk_keyword(
    catalog: &DefinitionCatalog,
    mut keyword: KeywordAbilityId,
    substitutions: &[TextWordSubstitution],
) -> KeywordAbilityId {
    let keywords = &catalog.registries.keywords;
    for &substitution in substitutions {
        if let TextWordSubstitution::BasicLandType { from, to } = substitution
            && keywords.id_for(from.landwalk_name()) == Some(keyword)
            && let Some(replacement) = keywords.id_for(to.landwalk_name())
        {
            keyword = replacement;
        }
    }
    keyword
}

pub(super) fn apply_basic_land_word(
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    current: &mut CurrentCharacteristics,
    from: BasicLandType,
    to: BasicLandType,
) {
    let Some(from_subtype) = catalog.registries.subtypes.id_for(from.oracle_name()) else {
        return;
    };
    let Some(to_subtype) = catalog.registries.subtypes.id_for(to.oracle_name()) else {
        return;
    };
    let had_from = current.type_line.subtypes.contains(&from_subtype);
    for subtype in &mut current.type_line.subtypes {
        if *subtype == from_subtype {
            *subtype = to_subtype;
        }
    }
    current.type_line.subtypes.sort_unstable();
    current.type_line.subtypes.dedup();

    // A basic land type's mana ability comes from the subtype (CR 305.6), so
    // it moves only when the subtype did. Granting the new type's ability
    // regardless let "Plains to Swamp" on a Mountain, which names a word
    // the Mountain does not have, make it tap for black as well as red.
    if had_from
        && let (Some((_, from_mana)), Some((_, to_mana))) = (
            rules.basic_land_types.get(&from),
            rules.basic_land_types.get(&to),
        )
    {
        match catalog.ability(*from_mana) {
            Some(basic) => current
                .abilities
                .retain(|ability| !is_same_mana_ability(catalog, *ability, basic)),
            None => current.abilities.retain(|ability| ability != from_mana),
        }
        if !current.abilities.contains(to_mana) {
            current.abilities.push(*to_mana);
            current.abilities.sort_unstable();
        }
    }

    let substitutions = [TextWordSubstitution::BasicLandType { from, to }];
    for keyword in &mut current.keywords {
        *keyword = substitute_landwalk_keyword(catalog, *keyword, &substitutions);
    }
    current.keywords.sort_unstable();
    current.keywords.dedup();
}

pub(super) fn apply_basic_land_type(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
    subtype: SubtypeId,
    mana_ability: AbilityDefId,
) {
    replace_land_subtypes(catalog, current);
    current.type_line.subtypes.push(subtype);
    current.abilities.clear();
    current.abilities.push(mana_ability);
    current.keywords.clear();
}

/// A basic land subtype grants mana even when the face has other abilities.
/// Reuse the registered typed program rather than treating reminder prose as
/// a printed activation, and preserve an already compiled equivalent ability.
pub(super) fn grant_basic_land_mana(
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    current: &mut CurrentCharacteristics,
) {
    let Some(land) = rules.land_type else {
        return;
    };
    if !current.type_line.card_types.contains(&land) {
        return;
    }
    for (subtype, mana_ability) in rules.basic_land_types.values() {
        if !current.type_line.subtypes.contains(subtype) {
            continue;
        }
        let Some(basic) = catalog.ability(*mana_ability) else {
            continue;
        };
        let already_present = current
            .abilities
            .iter()
            .any(|id| is_same_mana_ability(catalog, *id, basic));
        if !already_present {
            current.abilities.push(*mana_ability);
        }
    }
    current.abilities.sort_unstable();
}

/// The mana ability of a basic land type comes from the subtype (CR 305.6),
/// so a value that loses the subtype loses the ability, also where the card
/// prints it as reminder text.
pub(crate) fn drop_lost_land_mana(
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    before: &[SubtypeId],
    after: &[SubtypeId],
    abilities: &mut vizier_content_magic::TypeList<AbilityDefId>,
) {
    for (subtype, mana_ability) in rules.basic_land_types.values() {
        if before.contains(subtype)
            && !after.contains(subtype)
            && let Some(basic) = catalog.ability(*mana_ability)
        {
            abilities.retain(|id| !is_same_mana_ability(catalog, *id, basic));
        }
    }
}

/// Whether this ability does what the intrinsic ability of a basic land type
/// does. A basic land card prints that ability as reminder text, which
/// compiles to a definition of its own.
fn is_same_mana_ability(
    catalog: &DefinitionCatalog,
    id: AbilityDefId,
    basic: &AbilityDefinition,
) -> bool {
    catalog.ability(id).is_some_and(|ability| {
        ability.kind == basic.kind
            && ability.active_zones == basic.active_zones
            && ability.activation == basic.activation
            && ability.additional_costs == basic.additional_costs
            && ability.targets == basic.targets
            && ability.mode_choice == basic.mode_choice
            && ability.programs.continuous.is_empty()
            && ability.programs.condition.is_none()
            && ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id))
                == basic.programs.resolution.and_then(|id| catalog.program(id))
    })
}

/// Setting a land's subtype replaces land types and its intrinsic abilities
/// (CR 305.7), while retaining card types, supertypes and nonland subtypes.
pub(super) fn replace_land_subtypes(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) {
    current.type_line.subtypes.retain(|id| {
        catalog
            .registries
            .subtypes
            .get(*id)
            .is_some_and(|entry| !vizier_content_magic::is_land_subtype(&entry.external_id))
    });
    current.abilities.clear();
    current.keywords.clear();
}

pub(crate) use vizier_content_magic::removes_abilities_in_type_layer;
