//! One attached subject can receive both a keyword and a quoted ability.
use super::fragments::TokenBuilder;
use super::{
    RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextRenderer, RulesTextToken,
    TermCase,
};
use crate::{
    AbilityDefId, AbilityKind, StaticObjectRelation, StaticOperation, decode_static_operation,
};

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    catalog: &crate::DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let [keyword_id, grant_id] = ids else {
        return Ok(None);
    };
    let keyword = catalog
        .ability(*keyword_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let grant = catalog
        .ability(*grant_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let ([keyword_contribution], [grant_contribution]) = (
        keyword.static_contributions.as_slice(),
        grant.static_contributions.as_slice(),
    ) else {
        return Ok(None);
    };
    let selector = &keyword_contribution.selector;
    if keyword.owner != grant.owner
        || keyword.kind != AbilityKind::Static
        || grant.kind != AbilityKind::Static
        || selector != &grant_contribution.selector
        || selector.object_relation != StaticObjectRelation::AttachedToSource
        || !selector.subtypes.is_empty()
        || keyword_contribution.condition.is_some()
        || grant_contribution.condition.is_some()
    {
        return Ok(None);
    }
    let Some(program) = catalog.program(keyword_contribution.program) else {
        return Ok(None);
    };
    let Ok(StaticOperation::ModifyPowerToughness {
        power: 0,
        toughness: 0,
        keyword: Some(keyword),
    }) = decode_static_operation(program)
    else {
        return Ok(None);
    };
    let Some(program) = catalog.program(grant_contribution.program) else {
        return Ok(None);
    };
    let Ok(StaticOperation::GrantAbility {
        independent: false,
        ordinal,
        only_if_no_rampage: false,
    }) = decode_static_operation(program)
    else {
        return Ok(None);
    };
    let granted = catalog
        .abilities
        .iter()
        .find(|ability| ability.owner == grant.owner && ability.ordinal == ordinal)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let face = renderer
        .ability_source(grant.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let (subject, singular) = super::static_render::static_subject(catalog, Some(selector), true)?;
    if !singular {
        return Ok(None);
    }
    let keyword = catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered attached keyword",
        ))?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(" has ");
    output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
    output.text(" and \"");
    output.extend(renderer.render_granted_body(face, selector, granted)?);
    output.text("\"");
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens: output.finish(),
    }))
}
