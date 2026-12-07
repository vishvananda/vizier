//! For Mirrodin! is recognized from its typed entry action and fixed Rebel body.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("For Mirrodin! entry trigger");
    let token = super::token_creation_attachment_render::token(catalog, ability)?;
    let rebel = catalog
        .registries
        .subtypes
        .id_for("Rebel")
        .ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let mut red = crate::ColorSet::default();
    red.insert(crate::ManaColor::Red);
    if token.power != Some(crate::NumberExpr::Constant(2))
        || token.toughness != Some(crate::NumberExpr::Constant(2))
        || token.colors != red
        || token.type_line.card_types.as_slice() != [creature]
        || token.type_line.subtypes.as_slice() != [rebel]
        || !token.type_line.supertypes.is_empty()
        || !token.abilities.is_empty()
        || !token.keywords.is_empty()
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text("For Mirrodin!".into())])
}
