use crate::{DefinitionCatalog, RulesTextToken};

/// Magic uses the same singular and plural for these subtype nouns.
pub(super) fn suffix(catalog: &DefinitionCatalog, phrase: &[RulesTextToken]) -> &'static str {
    if let Some(RulesTextToken::Subtype(id, _)) = phrase.last()
        && catalog.registries.subtypes.get(*id).is_some_and(|entry| {
            matches!(
                entry.external_id.as_str(),
                "Eldrazi" | "Fish" | "Plains" | "Sheep"
            )
        })
    {
        ""
    } else {
        "s"
    }
}
