use crate::{
    DefinitionCatalog, StaticControllerScope, StaticObjectRelation, StaticOperation,
    StaticSelectorDefinition,
};

use super::super::fragments::TokenBuilder;
use super::super::static_render::static_subject;
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(crate) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if !super::exact_creature_selector(
        catalog,
        selector,
        StaticControllerScope::Any,
        StaticObjectRelation::AttachedToSource,
    ) {
        return Ok(None);
    }
    let Some(suffix) = effect_suffix(operations) else {
        return Ok(None);
    };
    let (subject, _) = static_subject(catalog, Some(selector), true)?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(suffix);
    Ok(Some(output.finish()))
}

fn effect_suffix(operations: &[StaticOperation]) -> Option<String> {
    match operations {
        [
            StaticOperation::GrantSelectedKeyword(granted),
            StaticOperation::RemoveSelectedKeyword(removed),
        ] => Some(format!(
            " has {} and loses {}.",
            granted.oracle_name().to_ascii_lowercase(),
            removed.oracle_name().to_ascii_lowercase()
        )),
        _ => None,
    }
}
