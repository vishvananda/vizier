use super::{
    BasicLandType, CharacteristicError, Color, ColorSet, GameInt, KeywordAbilityId, ObjectId,
    ObjectReference, PlayerId, TypedValue,
};

pub(super) fn captured_object(
    captures: &[TypedValue],
    index: usize,
) -> Result<ObjectId, CharacteristicError> {
    match captures.get(index) {
        Some(TypedValue::Object(ObjectReference::Live(object))) => Ok(*object),
        Some(_) => Err(CharacteristicError::InvalidEffectCapture),
        None => Err(CharacteristicError::MissingEffectCapture),
    }
}

pub(super) fn captured_integer(
    captures: &[TypedValue],
    index: usize,
) -> Result<GameInt, CharacteristicError> {
    match captures.get(index) {
        Some(TypedValue::Integer(value)) => Ok(*value),
        Some(_) => Err(CharacteristicError::InvalidEffectCapture),
        None => Err(CharacteristicError::MissingEffectCapture),
    }
}

pub(super) fn captured_basic_land_type(
    captures: &[TypedValue],
    index: usize,
) -> Result<BasicLandType, CharacteristicError> {
    match captures.get(index) {
        Some(TypedValue::BasicLandType(value)) => Ok(*value),
        Some(_) => Err(CharacteristicError::InvalidEffectCapture),
        None => Err(CharacteristicError::MissingEffectCapture),
    }
}

pub(super) fn captured_player(
    captures: &[TypedValue],
    index: usize,
) -> Result<PlayerId, CharacteristicError> {
    match captures.get(index) {
        Some(TypedValue::Player(player)) => Ok(*player),
        Some(_) => Err(CharacteristicError::InvalidEffectCapture),
        None => Err(CharacteristicError::MissingEffectCapture),
    }
}

pub(super) fn captured_color(
    captures: &[TypedValue],
    index: usize,
) -> Result<Color, CharacteristicError> {
    match captures.get(index) {
        Some(TypedValue::Color(color)) => Ok(*color),
        Some(_) => Err(CharacteristicError::InvalidEffectCapture),
        None => Err(CharacteristicError::MissingEffectCapture),
    }
}

pub(super) fn captured_keyword(
    captures: &[TypedValue],
    index: usize,
) -> Result<KeywordAbilityId, CharacteristicError> {
    match captures.get(index) {
        Some(TypedValue::KeywordAbility(keyword)) => Ok(*keyword),
        Some(_) => Err(CharacteristicError::InvalidEffectCapture),
        None => Err(CharacteristicError::MissingEffectCapture),
    }
}

pub(super) fn captured_supertype(
    captures: &[TypedValue],
    index: usize,
) -> Result<vizier_content_magic::Supertype, CharacteristicError> {
    let value = captured_integer(captures, index)?.get();
    vizier_content_magic::Supertype::from_runtime_tag(value)
        .ok_or(CharacteristicError::InvalidEffectCapture)
}

pub(super) fn singleton_color(color: Color) -> Result<ColorSet, CharacteristicError> {
    let bits = match color {
        Color::White => 1 << 0,
        Color::Blue => 1 << 1,
        Color::Black => 1 << 2,
        Color::Red => 1 << 3,
        Color::Green => 1 << 4,
    };
    ColorSet::from_bits(bits).map_err(|_| CharacteristicError::InvalidEffectCapture)
}

/// Applies a typed ability grant through the canonical characteristic owner.
pub(super) fn grant_ability(
    catalog: &vizier_content_magic::DefinitionCatalog,
    captures: &[TypedValue],
    target_capture: usize,
    ability_capture: usize,
    object: vizier_core::ObjectId,
    current: &mut crate::state::CurrentCharacteristics,
    independent: bool,
) -> Result<(), CharacteristicError> {
    let Some(TypedValue::AbilityDefinition(ability)) = captures.get(ability_capture) else {
        return Err(CharacteristicError::InvalidEffectCapture);
    };
    catalog
        .ability(*ability)
        .ok_or(CharacteristicError::UnknownAbility)?;
    if captured_object(captures, target_capture)? == object {
        let index = if independent {
            Some(
                current
                    .abilities
                    .partition_point(|existing| existing <= ability),
            )
        } else {
            current.abilities.binary_search(ability).err()
        };
        if let Some(index) = index {
            current.abilities.insert(index, *ability);
        }
    }
    Ok(())
}
