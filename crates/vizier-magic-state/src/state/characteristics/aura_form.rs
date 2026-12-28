//! Layer 4 of the reversible Aura form; supertypes and colors are retained.
use super::{CharacteristicError, CurrentCharacteristics};
use vizier_content_magic::DefinitionCatalog;

pub(super) fn apply(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) -> Result<(), CharacteristicError> {
    let enchantment = catalog
        .registries
        .card_types
        .id_for("Enchantment")
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    let aura = catalog
        .registries
        .subtypes
        .id_for("Aura")
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    current.type_line.card_types = [enchantment].into();
    current.type_line.subtypes = [aura].into();
    current.power = None;
    current.toughness = None;
    Ok(())
}

pub(super) fn remove(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) -> Result<(), CharacteristicError> {
    let aura = catalog
        .registries
        .subtypes
        .id_for("Aura")
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    current
        .type_line
        .subtypes
        .retain(|subtype| *subtype != aura);
    Ok(())
}
