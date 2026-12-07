use crate::{DefinitionCatalog, StaticObjectRelation, StaticOperation, StaticSelectorDefinition};

use super::super::fragments::TokenBuilder;
use super::super::static_render::static_subject;
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if selector.object_relation != StaticObjectRelation::AttachedToSource
        || operations != [StaticOperation::AttacksEachCombatIfAble]
    {
        return Ok(None);
    }
    let (subject, _) = static_subject(catalog, Some(selector), true)?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(" attacks each combat if able.");
    Ok(Some(output.finish()))
}
