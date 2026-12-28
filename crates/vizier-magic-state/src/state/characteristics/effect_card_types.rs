use super::type_change::apply_type_line;
use vizier_content_magic::{
    CardTypeChangeMode, CardTypeId, DefinitionCatalog, PermanentType, SubtypeId,
};
use vizier_core::ObjectId;

use super::captures::{captured_integer, captured_object};
use super::{
    CharacteristicEffectOperation, CharacteristicError, CurrentCharacteristics, TypedValue,
};

pub fn apply_captured_card_type_change(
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

pub fn apply_selected_card_types(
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
    // An effect that sets card types and names no subtype keeps the
    // subtypes that the new types have (CR 205.1a).
    let replaces = type_change == CardTypeChangeMode::Replace;
    if replaces && subtype.is_none() {
        super::type_change::retain_subtypes_of(catalog, &mut current.type_line, &card_types);
    }
    apply_type_line(
        &mut current.type_line,
        &card_types,
        subtype,
        type_change,
        replaces && subtype.is_some(),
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

#[cfg(any(test, feature = "test-support"))]
pub mod selected_tests {
    use super::apply_type_line;
    use vizier_content_magic::{CardTypeChangeMode, CardTypeId, SubtypeId, SupertypeId, TypeLine};

    #[cfg_attr(test, test)]
    pub fn replace_card_types_and_subtypes_preserves_supertypes() {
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

    #[cfg_attr(test, test)]
    pub fn retained_card_types_and_subtypes_are_added_once() {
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
