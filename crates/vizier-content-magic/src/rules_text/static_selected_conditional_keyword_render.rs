use crate::{
    AbilitySource, DefinitionCatalog, PermanentSetCondition, StaticOperation,
    StaticSelectorDefinition,
};

use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
    ability: &crate::AbilityDefinition,
    condition: Option<&PermanentSetCondition>,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let Some(condition) = condition else {
        return Ok(None);
    };
    let condition_tokens =
        super::super::permanent_condition_render::render_for_source(catalog, face, condition)?;
    let body = super::render_selected_permanent_effects(
        catalog,
        face,
        Some(selector),
        operations,
        ability,
        None,
    )?;
    let mut body = body;
    if body.pop() != Some(RulesTextToken::Text(".".to_owned())) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached conditional keyword sentence",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(body);
    output.text(" as long as ");
    output.extend(condition_tokens);
    output.text(".");
    Ok(Some(output.finish()))
}
