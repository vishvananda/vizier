//! Equipment uses the same attached selector as Auras with its own printed noun.

use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, StaticObjectRelation};

use super::{RulesTextErrorKind, RulesTextToken};

pub(in crate::rules_text) fn render_static_operation(
    renderer: &super::super::render::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let tokens = super::render_static_operation_inner(renderer, catalog, face, ability)?;
    Ok(equipped_subject(catalog, face, ability, tokens))
}

pub(super) fn equipped_subject(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mut tokens: Vec<RulesTextToken>,
) -> Vec<RulesTextToken> {
    let equipment = catalog.registries.subtypes.id_for("Equipment");
    if equipment.is_none_or(|subtype| !face.type_line.subtypes.contains(&subtype))
        || !ability.static_contributions.iter().any(|contribution| {
            contribution.selector.object_relation == StaticObjectRelation::AttachedToSource
        })
    {
        return tokens;
    }
    for token in &mut tokens {
        if let RulesTextToken::Text(value) = token {
            *value = value
                .replace("Enchanted ", "Equipped ")
                .replace("enchanted ", "equipped ");
        }
    }
    tokens
}
