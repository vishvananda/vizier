use crate::{
    AbilityDefinition, AbilityOwner, AbilityZone, ActivationSourceDisposition, DefinitionCatalog,
};

/// Ability words label ordinary hand-discard activations. Cycling and
/// typecycling retain their own printed keyword on the same face.
pub(super) fn hand_discard_word(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<&'static str> {
    let activation = ability.activation.as_ref()?;
    if activation.source_disposition != ActivationSourceDisposition::Discard
        || ability.active_zones.zones != [AbilityZone::Hand]
    {
        return None;
    }
    if super::artifact_animation_render::mechanic_name(catalog, ability)
        .is_some_and(|mechanic| matches!(mechanic, "card_flow.cycling" | "card_flow.typecycling"))
    {
        return None;
    }
    let keywords = match ability.owner {
        AbilityOwner::Face(id) => catalog.face(id).map(|face| &face.keywords),
        AbilityOwner::Token(id) => catalog.token(id).map(|token| &token.keywords),
    };
    keywords?.iter().find_map(|keyword| {
        match catalog
            .registries
            .keywords
            .get(*keyword)?
            .external_id
            .as_str()
        {
            "Bloodrush" => Some("Bloodrush — "),
            "Channel" => Some("Channel — "),
            _ => None,
        }
    })
}
