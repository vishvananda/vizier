use vizier_content_magic::{CardTypeChangeMode, DefinitionCatalog, PermanentType, SubtypeId};
use vizier_content_magic::{CardTypeId, TypeLine};

use super::{CharacteristicError, CurrentCharacteristics};

pub(super) fn apply_card_type_change(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
    card_type_mask: u8,
    type_change: CardTypeChangeMode,
    subtype: Option<SubtypeId>,
) -> Result<(), CharacteristicError> {
    if card_type_mask == 0 && subtype.is_none() {
        return Err(CharacteristicError::InvalidEffectCapture);
    }
    if type_change == CardTypeChangeMode::ReplaceLandSubtypes {
        super::land_types::replace_land_subtypes(catalog, current);
    }
    if type_change == CardTypeChangeMode::Replace {
        current.type_line.card_types.clear();
        if card_type_mask == PermanentType::Land.runtime_bit() && subtype.is_none() {
            retain_land_subtypes(catalog, &mut current.type_line);
        }
        if card_type_mask == PermanentType::Creature.runtime_bit() {
            // Subtypes of lost card types cannot remain on a creature-only object.
            current.type_line.subtypes.retain(|id| {
                catalog.registries.subtypes.get(*id).is_some_and(|entry| {
                    vizier_content_magic::is_creature_subtype(&entry.external_id)
                })
            });
        }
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
    apply_type_line(
        &mut current.type_line,
        &card_types,
        Some(subtype),
        CardTypeChangeMode::RetainExisting,
        false,
    );
    Ok(())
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
