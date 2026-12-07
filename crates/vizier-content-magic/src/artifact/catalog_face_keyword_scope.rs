//! Preserve keywords on the faces that print them in the catalog codec.
use crate::{CardDefinition, KeywordAbilityId, Layout, SemanticRegistries};

pub(super) fn split_keywords(registries: &SemanticRegistries) -> [Option<KeywordAbilityId>; 2] {
    ["Aftermath", "Jump-start"].map(|name| registries.keywords.id_for(name))
}

pub(super) fn separate_keywords(
    card: &CardDefinition,
    split_keywords: [Option<KeywordAbilityId>; 2],
) -> bool {
    matches!(
        card.layout,
        Layout::Transform | Layout::ModalDfc | Layout::Prepare
    ) || (card.layout == Layout::Split
        && split_keywords
            .into_iter()
            .flatten()
            .any(|id| card.keywords.contains(&id)))
}
