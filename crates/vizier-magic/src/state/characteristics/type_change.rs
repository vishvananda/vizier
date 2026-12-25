use vizier_content_magic::{CardTypeChangeMode, DefinitionCatalog, PermanentType, SubtypeId};
use vizier_content_magic::{CardTypeId, TypeLine, TypeList};

use super::{CharacteristicError, CurrentCharacteristics};

pub(super) fn apply_card_type_change(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
    card_type_mask: u8,
    type_change: CardTypeChangeMode,
    subtype: Option<SubtypeId>,
) -> Result<(), CharacteristicError> {
    if type_change == CardTypeChangeMode::ClearCreatureSubtypes {
        if card_type_mask != 0 || subtype.is_some() {
            return Err(CharacteristicError::InvalidEffectCapture);
        }
        remove_creature_subtypes(catalog, &mut current.type_line);
        return Ok(());
    }
    if type_change == CardTypeChangeMode::RemoveSubtype {
        let (0, Some(removed)) = (card_type_mask, subtype) else {
            return Err(CharacteristicError::InvalidEffectCapture);
        };
        current.type_line.subtypes.retain(|id| *id != removed);
        return Ok(());
    }
    if type_change == CardTypeChangeMode::AllCreatureSubtypes {
        if card_type_mask != 0 || subtype.is_some() {
            return Err(CharacteristicError::InvalidEffectCapture);
        }
        add_creature_subtypes(catalog, &mut current.type_line);
        return Ok(());
    }
    if type_change == CardTypeChangeMode::RemoveCardTypes {
        if card_type_mask == 0 || subtype.is_some() {
            return Err(CharacteristicError::InvalidEffectCapture);
        }
        let removed = PermanentType::ALL
            .into_iter()
            .filter(|kind| card_type_mask & kind.runtime_bit() != 0)
            .map(|kind| {
                catalog
                    .registries
                    .card_types
                    .id_for(kind.oracle_name())
                    .ok_or(CharacteristicError::UnknownEffectSelector)
            })
            .collect::<Result<Vec<_>, _>>()?;
        remove_card_types(catalog, &mut current.type_line, &removed);
        return Ok(());
    }
    if type_change == CardTypeChangeMode::ClearSubtypesOfCardType {
        let cleared = PermanentType::ALL
            .into_iter()
            .filter(|kind| card_type_mask & kind.runtime_bit() != 0)
            .map(|kind| {
                catalog
                    .registries
                    .card_types
                    .id_for(kind.oracle_name())
                    .ok_or(CharacteristicError::UnknownEffectSelector)
            })
            .collect::<Result<Vec<_>, _>>()?;
        clear_subtypes_of(catalog, &mut current.type_line, &cleared);
        return Ok(());
    }
    if card_type_mask == 0 && subtype.is_none() {
        return Err(CharacteristicError::InvalidEffectCapture);
    }
    if type_change == CardTypeChangeMode::ReplaceLandSubtypes {
        super::land_types::replace_land_subtypes(catalog, current);
    }
    let mut known_mask = 0u8;
    let mut card_types = Vec::new();
    for permanent_type in PermanentType::ALL {
        known_mask |= permanent_type.runtime_bit();
        if card_type_mask & permanent_type.runtime_bit() == 0 {
            continue;
        }
        let card_type = catalog
            .registries
            .card_types
            .id_for(permanent_type.oracle_name())
            .ok_or(CharacteristicError::UnknownEffectSelector)?;
        card_types.push(card_type);
    }
    if card_type_mask & !known_mask != 0 {
        return Err(CharacteristicError::InvalidEffectCapture);
    }
    // The new card types replace the old ones, and only the subtypes that
    // one of them can have stay (CR 205.1a).
    if type_change == CardTypeChangeMode::Replace {
        current.type_line.card_types.clear();
        retain_subtypes_of(catalog, &mut current.type_line, &card_types);
    }
    let Some(subtype) = subtype else {
        apply_type_line(
            &mut current.type_line,
            &card_types,
            None,
            CardTypeChangeMode::RetainExisting,
            false,
        );
        return Ok(());
    };
    let definition = catalog
        .registries
        .subtypes
        .get(subtype)
        .ok_or(CharacteristicError::InvalidEffectCapture)?;
    if (type_change == CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes
        || (type_change == CardTypeChangeMode::Replace
            && card_type_mask & PermanentType::Creature.runtime_bit() != 0))
        && vizier_content_magic::is_creature_subtype(&definition.external_id)
    {
        // Replacement removes prior creature subtypes, while retention
        // keeps them even when the same effect also adds Creature.
        remove_creature_subtypes(catalog, &mut current.type_line);
    }
    let gained = (type_change != CardTypeChangeMode::RetainExisting
        || can_gain_subtype(
            catalog,
            &current.type_line,
            &card_types,
            &definition.external_id,
        ))
    .then_some(subtype);
    apply_type_line(
        &mut current.type_line,
        &card_types,
        gained,
        CardTypeChangeMode::RetainExisting,
        false,
    );
    Ok(())
}

/// Remove each artifact, enchantment or land subtype of one of these card
/// types. Creature types and the card types stay.
pub(super) fn clear_subtypes_of(
    catalog: &DefinitionCatalog,
    line: &mut TypeLine,
    cleared: &[CardTypeId],
) {
    line.subtypes.retain(|id| {
        let required = catalog
            .registries
            .subtypes
            .get(*id)
            .and_then(|entry| {
                vizier_content_magic::noncreature_subtype_card_type(&entry.external_id)
            })
            .and_then(|kind| catalog.registries.card_types.id_for(kind.oracle_name()));
        required.is_none_or(|kind| !cleared.contains(&kind))
    });
}

/// An object gains an artifact or land type only if it has that card type,
/// or gains it in the same change (CR 205.3d).
pub(super) fn can_gain_subtype(
    catalog: &DefinitionCatalog,
    line: &TypeLine,
    added: &[CardTypeId],
    subtype: &str,
) -> bool {
    vizier_content_magic::noncreature_subtype_card_type(subtype).is_none_or(|required| {
        catalog
            .registries
            .card_types
            .id_for(required.oracle_name())
            .is_some_and(|id| line.card_types.contains(&id) || added.contains(&id))
    })
}

pub(super) fn apply_type_line(
    type_line: &mut TypeLine,
    card_types: &[CardTypeId],
    subtype: Option<SubtypeId>,
    type_change: CardTypeChangeMode,
    replace_subtypes: bool,
) -> bool {
    let before = type_line.clone();
    if type_change == CardTypeChangeMode::Replace {
        type_line.card_types.clear();
    }
    if replace_subtypes {
        type_line.subtypes.clear();
    }
    type_line.card_types.extend_from_slice(card_types);
    if let Some(subtype) = subtype {
        type_line.subtypes.push(subtype);
    }
    type_line.card_types.sort_unstable();
    type_line.card_types.dedup();
    type_line.subtypes.sort_unstable();
    type_line.subtypes.dedup();
    *type_line != before
}

/// Replacing a creature subtype preserves subtypes belonging to other card types.
pub(super) fn remove_creature_subtypes(catalog: &DefinitionCatalog, line: &mut TypeLine) {
    line.subtypes.retain(|id| {
        catalog
            .registries
            .subtypes
            .get(*id)
            .is_some_and(|entry| !vizier_content_magic::is_creature_subtype(&entry.external_id))
    });
}

/// Every creature type of the pack, for an object that can have one
/// (CR 205.3d). The work is linear in the creature type vocabulary.
pub(super) fn add_creature_subtypes(catalog: &DefinitionCatalog, line: &mut TypeLine) {
    let has = |name| {
        catalog
            .registries
            .card_types
            .id_for(name)
            .is_some_and(|id| line.card_types.contains(&id))
    };
    if !has("Creature") && !has("Kindred") {
        return;
    }
    line.subtypes.extend(
        vizier_content_magic::CREATURE_SUBTYPES
            .lines()
            .filter_map(|subtype| catalog.registries.subtypes.id_for(subtype)),
    );
    line.subtypes.sort_unstable();
    line.subtypes.dedup();
}

/// An object that loses a card type loses the subtypes that only that type
/// has (CR 205.1a). Supertypes stay.
pub(super) fn remove_card_types(
    catalog: &DefinitionCatalog,
    line: &mut TypeLine,
    removed: &[CardTypeId],
) {
    line.card_types.retain(|id| !removed.contains(id));
    let remaining = line.card_types.clone();
    retain_subtypes_of(catalog, line, &remaining);
}

/// An object whose card types are set keeps only the subtypes that the new
/// types have (CR 205.1a). Supertypes stay.
pub(crate) fn set_card_types(
    catalog: &DefinitionCatalog,
    line: &mut TypeLine,
    types: &TypeList<CardTypeId>,
) {
    line.card_types.clone_from(types);
    let types = line.card_types.clone();
    retain_subtypes_of(catalog, line, &types);
}

/// Keep the subtypes that one of these card types can have (CR 205.3).
/// The work is linear in the subtypes of the object.
fn retain_subtypes_of(catalog: &DefinitionCatalog, line: &mut TypeLine, types: &[CardTypeId]) {
    let has = |name: &str| {
        catalog
            .registries
            .card_types
            .id_for(name)
            .is_some_and(|id| types.contains(&id))
    };
    let creature = has("Creature") || has("Kindred");
    let artifact = has("Artifact");
    let land = has("Land");
    let enchantment = has("Enchantment");
    let planeswalker = has("Planeswalker");
    let battle = has("Battle");
    line.subtypes.retain(|id| {
        catalog.registries.subtypes.get(*id).is_some_and(|entry| {
            let name = entry.external_id.as_str();
            if vizier_content_magic::is_creature_subtype(name) {
                creature
            } else if vizier_content_magic::is_land_subtype(name) {
                land
            } else if vizier_content_magic::noncreature_subtype_card_type(name)
                == Some(PermanentType::Artifact)
            {
                artifact
            } else if ENCHANTMENT_SUBTYPES.contains(&name) {
                enchantment
            } else if name == "Siege" {
                battle
            } else {
                // The other subtypes of permanents are planeswalker types.
                planeswalker
            }
        })
    });
}

/// CR 205.3h.
const ENCHANTMENT_SUBTYPES: &[&str] = &[
    "Aura",
    "Background",
    "Cartouche",
    "Case",
    "Class",
    "Curse",
    "Role",
    "Room",
    "Rune",
    "Saga",
    "Shard",
    "Shrine",
];

/// Setting only the Land card type preserves the subtypes associated with Land.
pub(super) fn retain_land_subtypes(catalog: &DefinitionCatalog, line: &mut TypeLine) {
    line.subtypes.retain(|id| {
        catalog
            .registries
            .subtypes
            .get(*id)
            .is_some_and(|entry| vizier_content_magic::is_land_subtype(&entry.external_id))
    });
}

#[cfg(test)]
#[path = "type_change_chosen_tests.rs"]
mod chosen_tests;

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::{CardPack, MagicEngine};
    use vizier_core::{MatchId, PlayerId};

    pub(crate) fn replacing_creature_type_keeps_supertypes_and_replaces_creature_subtypes() {
        super::chosen_tests::chosen_type_replacement_keeps_noncreature_subtypes_and_other_characteristics();
        let sources = [
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000a21","name":"Generic Legendary Human","layout":"normal","type_line":"Legendary Creature — Human Warrior","power":"3","toughness":"4"}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000a22","name":"Generic Frog","layout":"normal","type_line":"Creature — Frog","power":"1","toughness":"1"}"#,
        ];
        let pack = CardPack::from_json_lines(&sources.join("\n")).unwrap();
        let human = pack.id_for_name("Generic Legendary Human").unwrap();
        let engine = MagicEngine::new_with_opening_hands(
            MatchId([41; 16]),
            [42; 32],
            pack,
            [
                (PlayerId(1), vec![human, human]),
                (PlayerId(2), vec![human, human]),
            ],
            2,
        )
        .unwrap();
        let object = engine.state.objects().iter().next().unwrap().0;
        let catalog = engine.pack.catalog();
        let frog = catalog.registries.subtypes.id_for("Frog").unwrap();
        let mut current = engine.current_characteristics(object).unwrap();

        apply_card_type_change(
            catalog,
            &mut current,
            PermanentType::Creature.runtime_bit(),
            CardTypeChangeMode::Replace,
            Some(frog),
        )
        .unwrap();

        assert_eq!(current.type_line.card_types.len(), 1);
        assert_eq!(
            catalog
                .registries
                .card_types
                .get(current.type_line.card_types[0])
                .unwrap()
                .external_id,
            "Creature"
        );
        assert!(
            current.type_line.supertypes.iter().any(|id| catalog
                .registries
                .supertypes
                .get(*id)
                .unwrap()
                .external_id
                == "Legendary")
        );
        assert_eq!(current.type_line.subtypes, vec![frog]);
    }
}
