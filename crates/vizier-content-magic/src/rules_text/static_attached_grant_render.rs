use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, PermanentSetQuantifier,
    StaticContribution, StaticObjectRelation, StaticOperation,
};

use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    renderer: &super::super::render::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    contribution: Option<&StaticContribution>,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let Some(contribution) = contribution else {
        return Ok(None);
    };
    let Some(condition) = contribution.condition.as_ref() else {
        return Ok(None);
    };
    if !matches!(
        condition.quantifier,
        PermanentSetQuantifier::AttachedObjectHasCardType(_)
    ) || contribution.selector.object_relation != StaticObjectRelation::AttachedToSource
        || !matches!(operations, [StaticOperation::GrantAbility { .. }])
    {
        return Ok(None);
    }
    let mut tokens = vec![RulesTextToken::Text("As long as ".to_owned())];
    tokens.extend(super::super::permanent_condition_render::render_for_source(
        catalog, face, condition,
    )?);
    tokens.push(RulesTextToken::Text(", ".to_owned()));
    tokens.extend(renderer.render_granted_ability_tokens_for_subject(ability, Some("it"))?);
    Ok(Some(tokens))
}
