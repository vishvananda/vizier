//! Links are scoped to the crafted battlefield incarnation and exact exiled
//! card incarnations. Tokens, departed materials, and blinked hosts do not count.
use super::{
    CharacteristicError, CharacteristicRules, MagicState, ObjectReference, ObjectRole,
    derive_characteristics,
};
use vizier_content_magic::{ColorSet, DefinitionCatalog};
use vizier_core::ObjectId;

pub(crate) const MATERIAL_DESIGNATION: super::DesignationKindId = super::DesignationKindId(19);

pub(crate) fn colors(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<ColorSet, CharacteristicError> {
    let mut bits = 0;
    for material in cards(state, source) {
        bits |= derive_characteristics(state, catalog, rules, material)?
            .colors
            .bits();
    }
    Ok(ColorSet::from_bits(bits).expect("union of validated colors"))
}

pub(crate) fn cards(state: &MagicState, source: ObjectId) -> Vec<ObjectId> {
    cards_for_reference(state, &ObjectReference::Live(source))
}

/// Materials linked to the exact crafted incarnation, including a trigger source
/// that has since left the battlefield.  A returning host and a material that
/// leaves exile are new objects and must not inherit the old link.
pub(crate) fn cards_for_reference(state: &MagicState, source: &ObjectReference) -> Vec<ObjectId> {
    let Some(host) = super::exile_record::holder(state, source) else {
        return Vec::new();
    };
    if !matches!(host.role, ObjectRole::Permanent(_)) {
        return Vec::new();
    }
    super::exile_record::members(state, host, |kind| kind == MATERIAL_DESIGNATION)
}

/// Current creature cards among the exact still-exiled craft materials.  The
/// source can be the last-known crafted incarnation retained by its trigger.
pub(crate) fn creature_cards_for_reference(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: &ObjectReference,
) -> Result<Vec<ObjectId>, CharacteristicError> {
    let Some(creature) = catalog.registries.card_types.id_for("Creature") else {
        return Ok(Vec::new());
    };
    let mut selected = Vec::new();
    for card in cards_for_reference(state, source) {
        if derive_characteristics(state, catalog, rules, card)?
            .type_line
            .card_types
            .contains(&creature)
        {
            selected.push(card);
        }
    }
    Ok(selected)
}

pub(crate) fn granted_abilities(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<Vec<(vizier_content_magic::AbilityDefId, ObjectReference)>, CharacteristicError> {
    let mut abilities = Vec::new();
    for card in cards(state, source) {
        let current =
            super::characteristics::derive_before_power_toughness(state, catalog, rules, card)?;
        for id in current.abilities {
            if catalog
                .ability(id)
                .is_some_and(|ability| ability.kind == vizier_content_magic::AbilityKind::Activated)
            {
                abilities.push((id, ObjectReference::Live(card)));
            }
        }
    }
    abilities.sort_unstable_by_key(|(id, origin)| (*id, origin.clone()));
    Ok(abilities)
}

pub(crate) fn apply_abilities(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    current: &mut super::CurrentCharacteristics,
) -> Result<bool, CharacteristicError> {
    let granted = granted_abilities(state, catalog, rules, source)?;
    let changed = !granted.is_empty();
    current
        .abilities
        .extend(granted.into_iter().map(|(id, _)| id));
    current.abilities.sort_unstable();
    Ok(changed)
}
