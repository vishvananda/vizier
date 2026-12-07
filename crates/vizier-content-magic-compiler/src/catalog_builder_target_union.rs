use super::{CatalogError, SemanticRegistries, TargetPredicate, card_type_ids, registry_id};

pub(super) fn lower(
    registries: &SemanticRegistries,
    card_types: &[crate::PermanentType],
    subtypes: &[String],
) -> Result<TargetPredicate, CatalogError> {
    let card_types = card_type_ids(registries, card_types)?;
    let mut subtypes = subtypes
        .iter()
        .map(|subtype| registry_id(&registries.subtypes, subtype))
        .collect::<Result<Vec<_>, _>>()?;
    subtypes.sort_unstable();
    subtypes.dedup();
    if card_types.is_empty() || subtypes.is_empty() {
        return Err(CatalogError::InvalidReference);
    }
    Ok(TargetPredicate::PermanentTypesOrSubtypes {
        card_types,
        subtypes,
    })
}
