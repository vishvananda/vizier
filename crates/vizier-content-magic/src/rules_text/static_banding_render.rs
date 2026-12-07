use crate::{
    AbilitySource, DefinitionCatalog, StaticControllerScope, StaticObjectRelation,
    StaticSelectorDefinition,
};

use super::super::fragments::TokenBuilder;
use super::super::token::RulesTextToken;

pub(super) fn render_bands_with_other(face: AbilitySource<'_>) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("bands with other creatures named ");
    output.token(RulesTextToken::CardName(face.name));
    output.text(".");
    output.finish()
}

pub(super) fn render_legendary_bands_with_other(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
) -> Result<Vec<RulesTextToken>, super::super::token::RulesTextErrorKind> {
    let invalid = super::super::token::RulesTextErrorKind::InvalidProgramShape(
        "legendary bands-with-other selector",
    );
    let selector = selector.ok_or_else(|| invalid.clone())?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(|| invalid.clone())?;
    let legendary = catalog
        .registries
        .supertypes
        .id_for("Legendary")
        .ok_or_else(|| invalid.clone())?;
    if selector.permanent_types != [creature]
        || selector.supertype != Some(legendary)
        || selector.controller != StaticControllerScope::SourceController
        || selector.object_relation != StaticObjectRelation::Any
        || !selector.subtypes.is_empty()
    {
        return Err(invalid.clone());
    }
    let color = selector.color.ok_or(invalid)?;
    let mut output = TokenBuilder::default();
    output.token(RulesTextToken::Color(
        color,
        super::super::token::TermCase::Capitalized,
    ));
    output.text(" legendary creatures you control have \"bands with other legendary creatures.\"");
    Ok(output.finish())
}
