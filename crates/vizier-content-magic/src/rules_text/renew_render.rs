use crate::{
    AbilityDefinition, AbilityOwner, AbilityZone, ActivationSourceDisposition, DefinitionCatalog,
};

pub(super) fn is_renew(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    if !ability.activation.as_ref().is_some_and(|activation| {
        activation.source_disposition == ActivationSourceDisposition::Exile
    }) || ability.active_zones.zones != [AbilityZone::Graveyard]
    {
        return false;
    }
    let keywords = match ability.owner {
        AbilityOwner::Face(id) => catalog.face(id).map(|face| &face.keywords),
        AbilityOwner::Token(id) => catalog.token(id).map(|token| &token.keywords),
    };
    keywords.is_some_and(|keywords| {
        keywords.iter().any(|keyword| {
            catalog
                .registries
                .keywords
                .get(*keyword)
                .is_some_and(|entry| entry.external_id == "Renew")
        })
    })
}
