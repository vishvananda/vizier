use super::{CatalogError, SemanticRegistries, TargetPredicate, card_type_name_ids};
use vizier_content_magic::TargetControllerRelation;

pub(super) fn lower(
    registries: &SemanticRegistries,
    card_types: &[String],
) -> Result<TargetPredicate, CatalogError> {
    Ok(TargetPredicate::SpellCharacteristics {
        required_types: card_type_name_ids(registries, card_types)?,
        controller: TargetControllerRelation::SourceController,
        excluding_abilities_from_other_sources: None,
    })
}
