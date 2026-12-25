use super::type_change::apply_type_line;
use vizier_content_magic::{
    CardTypeChangeMode, CardTypeId, DefinitionCatalog, PermanentType, SubtypeId,
};
use vizier_core::ObjectId;

use super::captures::{captured_integer, captured_object};
use super::{
    CharacteristicEffectOperation, CharacteristicError, CurrentCharacteristics, TypedValue,
};

pub(super) fn apply_captured_card_type_change(
    catalog: &DefinitionCatalog,
    captures: &[TypedValue],
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    operation: CharacteristicEffectOperation,
) -> Result<(), CharacteristicError> {
    let CharacteristicEffectOperation::ChangeCapturedCardTypes {
        target_capture,
        card_types_capture,
        type_change_capture,
        subtype_capture,
    } = operation
    else {
        unreachable!("captured card type operation")
    };
    if captured_object(captures, target_capture)? != object {
        return Ok(());
    }
    let card_type_mask = u8::try_from(captured_integer(captures, card_types_capture)?.get())
        .map_err(|_| CharacteristicError::InvalidEffectCapture)?;
    let type_change = vizier_content_magic::CardTypeChangeMode::from_runtime_tag(
        captured_integer(captures, type_change_capture)?.get(),
    )
    .ok_or(CharacteristicError::InvalidEffectCapture)?;
    let subtype_index = captured_integer(captures, subtype_capture)?.get();
    let subtype = if subtype_index == -1 {
        None
    } else {
        Some(SubtypeId::from_index(
            u32::try_from(subtype_index).map_err(|_| CharacteristicError::InvalidEffectCapture)?,
        ))
    };
    super::type_change::apply_card_type_change(
        catalog,
        current,
        card_type_mask,
        type_change,
        subtype,
    )
}

/// The source holds one chosen value of each kind (rule 614.12a). Before the
/// choice the change adds nothing.
pub(super) fn apply_source_chosen_subtype(
    state: &crate::state::MagicState,
    catalog: &DefinitionCatalog,
    source: ObjectId,
    current: &mut CurrentCharacteristics,
    land: bool,
    type_change: CardTypeChangeMode,
) -> Result<bool, CharacteristicError> {
    let kind = if land {
        vizier_rules::EntryValueKind::BasicLandType
    } else {
        vizier_rules::EntryValueKind::CreatureType
    };
    let chosen = state
        .objects()
        .get(source)
        .and_then(|source| super::permanent_condition::entry_choice(state, source, kind));
    let subtype = match chosen {
        Some(TypedValue::CreatureType(subtype)) if !land => *subtype,
        Some(TypedValue::BasicLandType(chosen)) if land => catalog
            .registries
            .subtypes
            .id_for(chosen.oracle_name())
            .ok_or(CharacteristicError::UnknownEffectSelector)?,
        Some(_) => return Err(CharacteristicError::InvalidEffectCapture),
        None => return Ok(false),
    };
    let before = current.type_line.clone();
    super::type_change::apply_card_type_change(catalog, current, 0, type_change, Some(subtype))?;
    Ok(current.type_line != before)
}

pub(super) fn apply_selected_card_types(
    catalog: &DefinitionCatalog,
    rules: &super::CharacteristicRules,
    current: &mut CurrentCharacteristics,
    card_types: [Option<PermanentType>; 4],
    subtype: Option<&'static str>,
    type_change: CardTypeChangeMode,
) -> Result<bool, CharacteristicError> {
    let card_types = card_types
        .iter()
        .flatten()
        .map(|card_type| {
            catalog
                .registries
                .card_types
                .id_for(card_type.oracle_name())
                .ok_or(CharacteristicError::UnknownEffectSelector)
        })
        .collect::<Result<Vec<CardTypeId>, _>>()?;
    // An added artifact or land type needs its card type (CR 205.3d).
    let gained = type_change != CardTypeChangeMode::RetainExisting
        || subtype.is_none_or(|name| {
            super::type_change::can_gain_subtype(catalog, &current.type_line, &card_types, name)
        });
    let subtype = subtype
        .map(|name| {
            catalog
                .registries
                .subtypes
                .id_for(name)
                .ok_or(CharacteristicError::UnknownEffectSelector)
        })
        .transpose()?
        .filter(|_| gained);
    let before = current.type_line.clone();
    if type_change == CardTypeChangeMode::ClearCreatureSubtypes {
        super::type_change::remove_creature_subtypes(catalog, &mut current.type_line);
        return Ok(current.type_line != before);
    }
    if type_change == CardTypeChangeMode::AllCreatureSubtypes {
        super::type_change::add_creature_subtypes(catalog, &mut current.type_line);
        return Ok(current.type_line != before);
    }
    if type_change == CardTypeChangeMode::RemoveCardTypes {
        super::type_change::remove_card_types(catalog, &mut current.type_line, &card_types);
        return Ok(current.type_line != before);
    }
    if type_change == CardTypeChangeMode::RemoveSubtype {
        current.type_line.subtypes.retain(|id| Some(*id) != subtype);
        return Ok(current.type_line != before);
    }
    if type_change == CardTypeChangeMode::ClearSubtypesOfCardType {
        super::type_change::clear_subtypes_of(catalog, &mut current.type_line, &card_types);
        return Ok(current.type_line != before);
    }
    if type_change == CardTypeChangeMode::ReplaceLandSubtypes {
        super::land_types::replace_land_subtypes(catalog, current);
    }
    if type_change == CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes
        && subtype.is_some_and(|id| {
            catalog
                .registries
                .subtypes
                .get(id)
                .is_some_and(|entry| vizier_content_magic::is_creature_subtype(&entry.external_id))
        })
    {
        super::type_change::remove_creature_subtypes(catalog, &mut current.type_line);
    }
    let keeps_land_subtypes = type_change == CardTypeChangeMode::Replace
        && subtype.is_none()
        && rules
            .land_type
            .is_some_and(|land| card_types.as_slice() == [land]);
    if keeps_land_subtypes {
        super::type_change::retain_land_subtypes(catalog, &mut current.type_line);
    }
    apply_type_line(
        &mut current.type_line,
        &card_types,
        subtype,
        type_change,
        type_change == CardTypeChangeMode::Replace && !keeps_land_subtypes,
    );
    let mut changed = current.type_line != before;
    // CR 305.7: setting a basic land subtype replaces the land's own
    // abilities in layer 4. Later ability effects may still grant or remove
    // abilities; this is not a layer-6 "loses all abilities" instruction.
    if type_change == CardTypeChangeMode::Replace
        && card_types.iter().any(|id| Some(*id) == rules.land_type)
        && let Some((subtype, mana_ability)) = rules
            .basic_land_types
            .values()
            .find(|(id, _)| Some(*id) == subtype)
    {
        changed |= current.abilities.as_slice() != [*mana_ability] || !current.keywords.is_empty();
        super::land_types::apply_basic_land_type(catalog, current, *subtype, *mana_ability);
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ObjectReference;
    use crate::{CardPack, MagicEngine};
    use vizier_core::{MatchId, PlayerId};

    #[test]
    fn subtype_only_amass_changes_accumulate_on_exact_incarnation() {
        super::super::static_contribution::hand_size::tests::source_controller_hand_size_counts_only_cards_in_that_player_hand();
        super::super::type_change::tests::replacing_creature_type_keeps_supertypes_and_replaces_creature_subtypes();
        super::land_tests::basic_land_replacement_obeys_ability_layers();
        super::selected_tests::replace_card_types_and_subtypes_preserves_supertypes();
        super::selected_tests::retained_card_types_and_subtypes_are_added_once();
        let sources = [
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000a11","name":"Generic Army","layout":"normal","type_line":"Creature — Army","power":"1","toughness":"1"}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000a12","name":"Generic Orc","layout":"normal","type_line":"Creature — Orc","power":"1","toughness":"1"}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000a13","name":"Generic Goblin","layout":"normal","type_line":"Creature — Goblin","power":"1","toughness":"1"}"#,
        ];
        let pack = CardPack::from_json_lines(&sources.join("\n")).unwrap();
        let army = pack.id_for_name("Generic Army").unwrap();
        let engine = MagicEngine::new_with_opening_hands(
            MatchId([31; 16]),
            [32; 32],
            pack,
            [
                (PlayerId(1), vec![army, army]),
                (PlayerId(2), vec![army, army]),
            ],
            2,
        )
        .unwrap();
        let objects = engine
            .state
            .objects()
            .iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>();
        let target = objects[0];
        let other = objects[1];
        let baseline = engine.current_characteristics(target).unwrap();
        let mut current = baseline.clone();
        let operation = CharacteristicEffectOperation::ChangeCapturedCardTypes {
            target_capture: 0,
            card_types_capture: 1,
            type_change_capture: 2,
            subtype_capture: 3,
        };
        let catalog = engine.pack.catalog();
        super::super::condition_text::assert_color_alternative_substitution(catalog);
        for name in ["Orc", "Goblin", "Orc"] {
            let subtype = catalog.registries.subtypes.id_for(name).unwrap();
            let captures = vec![
                TypedValue::Object(ObjectReference::Live(target)),
                TypedValue::Integer(0_i64.into()),
                TypedValue::Integer(
                    vizier_content_magic::CardTypeChangeMode::RetainExisting
                        .runtime_tag()
                        .into(),
                ),
                TypedValue::Integer(i64::from(subtype.index()).into()),
            ];
            apply_captured_card_type_change(catalog, &captures, target, &mut current, operation)
                .unwrap();
            assert!(current.type_line.subtypes.contains(&subtype));
            assert_eq!(current.type_line.card_types, baseline.type_line.card_types);
            let mut independent = baseline.clone();
            apply_captured_card_type_change(catalog, &captures, other, &mut independent, operation)
                .unwrap();
            assert_eq!(independent, baseline);
            let mut reentered = baseline.clone();
            let successor = ObjectId::from_parts(target.slot, target.generation + 1);
            apply_captured_card_type_change(
                catalog,
                &captures,
                successor,
                &mut reentered,
                operation,
            )
            .unwrap();
            assert_eq!(reentered, baseline);
        }
        assert_eq!(current.type_line.subtypes.len(), 3);
    }
}

#[cfg(test)]
pub(super) mod selected_tests {
    use super::apply_type_line;
    use vizier_content_magic::{CardTypeChangeMode, CardTypeId, SubtypeId, SupertypeId, TypeLine};

    pub(crate) fn replace_card_types_and_subtypes_preserves_supertypes() {
        let mut line = TypeLine {
            supertypes: [SupertypeId::from_index(0)].into(),
            card_types: [CardTypeId::from_index(3)].into(),
            subtypes: [SubtypeId::from_index(4)].into(),
        };

        assert!(apply_type_line(
            &mut line,
            &[CardTypeId::from_index(0), CardTypeId::from_index(1)],
            Some(SubtypeId::from_index(2)),
            CardTypeChangeMode::Replace,
            true,
        ));
        assert_eq!(line.supertypes, [SupertypeId::from_index(0)]);
        assert_eq!(
            line.card_types,
            [CardTypeId::from_index(0), CardTypeId::from_index(1)]
        );
        assert_eq!(line.subtypes, [SubtypeId::from_index(2)]);
    }

    pub(crate) fn retained_card_types_and_subtypes_are_added_once() {
        let mut line = TypeLine {
            supertypes: vizier_content_magic::TypeList::default(),
            card_types: [CardTypeId::from_index(3)].into(),
            subtypes: [SubtypeId::from_index(4)].into(),
        };
        let card_types = [CardTypeId::from_index(1)];

        assert!(apply_type_line(
            &mut line,
            &card_types,
            Some(SubtypeId::from_index(2)),
            CardTypeChangeMode::RetainExisting,
            false,
        ));
        assert!(!apply_type_line(
            &mut line,
            &card_types,
            Some(SubtypeId::from_index(2)),
            CardTypeChangeMode::RetainExisting,
            false,
        ));
        assert_eq!(
            line.card_types,
            [CardTypeId::from_index(1), CardTypeId::from_index(3)]
        );
        assert_eq!(
            line.subtypes,
            [SubtypeId::from_index(2), SubtypeId::from_index(4)]
        );
    }
}

#[cfg(test)]
#[path = "land_types_tests.rs"]
mod land_tests;
