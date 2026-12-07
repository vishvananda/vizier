use crate::{DefinitionCatalog, StaticObjectRelation, StaticOperation, StaticSelectorDefinition};

use super::super::fragments::TokenBuilder;
use super::super::static_render::static_subject;
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if selector.object_relation != StaticObjectRelation::AttachedToSource {
        return Ok(None);
    }
    let [
        StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword: None,
        },
        StaticOperation::AssignCombatDamageUsingToughness,
    ] = operations
    else {
        return Ok(None);
    };
    let (subject, _) = static_subject(catalog, Some(selector), true)?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(" gets ");
    super::super::fragments::append_power_toughness_modifier(
        &mut output,
        crate::NumberExpr::Constant(*power),
        crate::NumberExpr::Constant(*toughness),
    );
    output.text(" and assigns combat damage equal to its toughness rather than its power.");
    Ok(Some(output.finish()))
}
