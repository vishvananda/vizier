use vizier_content_magic::DefinitionCatalog;

use super::{CharacteristicError, CurrentCharacteristics};

pub(super) fn set_card_name(
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
    hash: vizier_core::Hash256,
) -> Result<bool, CharacteristicError> {
    let (name, _) = vizier_content_magic::card_name_by_semantic_hash(catalog, hash)
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    if current.name == name {
        return Ok(false);
    }
    current.name = name;
    Ok(true)
}
