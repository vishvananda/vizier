//! Living weapon is decoded from its entry trigger and typed creation action.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn block(
    renderer: &super::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    canonical: &super::CanonicalAbility,
    ability: &AbilityDefinition,
) -> Result<super::RulesTextBlock, RulesTextErrorKind> {
    let face = renderer
        .ability_source(ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let mut tokens = render(catalog, face, ability)?;
    if renderer.reminder_policy() == super::ReminderPolicy::Standard {
        tokens.push(RulesTextToken::Text(
            " (When this Equipment enters, create a 0/0 black Phyrexian Germ creature token, then attach this to it.)".into(),
        ));
    }
    Ok(super::RulesTextBlock {
        source: super::RulesTextBlockSource::Ability(canonical.id),
        tokens,
    })
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("living weapon entry trigger");
    let token = super::token_creation_attachment_render::token(catalog, ability)?;
    if token.power != Some(crate::NumberExpr::Constant(0))
        || token.toughness != Some(crate::NumberExpr::Constant(0))
    {
        return Err(invalid());
    }
    let germ = catalog
        .registries
        .subtypes
        .id_for("Germ")
        .ok_or_else(invalid)?;
    let phyrexian = catalog
        .registries
        .subtypes
        .id_for("Phyrexian")
        .ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let mut black = crate::ColorSet::default();
    black.insert(crate::ManaColor::Black);
    if token.colors != black
        || token.type_line.card_types.as_slice() != [creature]
        || (token.type_line.subtypes.len() != 2
            || !token.type_line.subtypes.contains(&germ)
            || !token.type_line.subtypes.contains(&phyrexian))
        || !token.abilities.is_empty()
        || !token.keywords.is_empty()
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text("Living weapon".into())])
}
