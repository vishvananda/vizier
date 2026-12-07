use super::CardPackError;
use vizier_content_magic::DefinitionCatalog;

pub(super) fn verify(catalog: &DefinitionCatalog) -> Result<(), CardPackError> {
    // Battles have no defense, damage, or state-based rules yet. Tokens have
    // no printed loyalty, so planeswalker tokens cannot enter correctly.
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
    if let Some(planeswalker) = catalog.registries.card_types.id_for("Planeswalker")
        && catalog
            .tokens
            .iter()
            .any(|token| token.type_line.card_types.contains(&planeswalker))
    {
        return Err(CardPackError::UnsupportedPermanentType(planeswalker));
    }
    Ok(())
}
