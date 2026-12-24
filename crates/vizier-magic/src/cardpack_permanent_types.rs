use super::CardPackError;
use vizier_content_magic::DefinitionCatalog;

pub(super) fn verify(catalog: &DefinitionCatalog) -> Result<(), CardPackError> {
    // Battles have no defense, damage, or state-based rules yet.
    if let Some(battle) = catalog.registries.card_types.id_for("Battle")
        && catalog
            .faces
            .iter()
            .map(|face| &face.type_line)
            .chain(catalog.tokens.iter().map(|token| &token.type_line))
            .any(|types| types.card_types.contains(&battle))
    {
        return Err(CardPackError::UnsupportedPermanentType(battle));
    }
    Ok(())
}
