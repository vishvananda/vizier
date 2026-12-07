//! A keyword and a quoted activation granted by one attached-permanent clause.
use super::{
    RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextRenderer, RulesTextToken,
};
use crate::{
    AbilityDefId, AbilityDefinition, AbilityKind, DefinitionCatalog, StaticContribution,
    StaticObjectRelation, StaticOperation, decode_static_operation,
};

fn granted(
    catalog: &DefinitionCatalog,
    id: AbilityDefId,
) -> Option<(&StaticContribution, &AbilityDefinition)> {
    let ability = catalog.ability(id)?;
    let [contribution] = ability.static_contributions.as_slice() else {
        return None;
    };
    if ability.kind != AbilityKind::Static
        || contribution.condition.is_some()
        || contribution.selector.object_relation != StaticObjectRelation::AttachedToSource
    {
        return None;
    }
    let StaticOperation::GrantAbility {
        ordinal,
        independent: false,
        only_if_no_rampage: false,
    } = decode_static_operation(catalog.program(contribution.program)?).ok()?
    else {
        return None;
    };
    let nested = catalog.ability(catalog.ability_on_owner(ability.owner, ordinal)?)?;
    Some((contribution, nested))
}

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let [first, second] = ids else {
        return Ok(None);
    };
    let Some((keyword_grant, keyword)) = granted(catalog, *first) else {
        return Ok(None);
    };
    let Some((activation_grant, activation)) = granted(catalog, *second) else {
        return Ok(None);
    };
    if keyword_grant.selector != activation_grant.selector {
        return Ok(None);
    }
    let face = renderer
        .ability_source(keyword.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let Ok(mut keyword_tokens) = super::ward_render::render(catalog, face, keyword) else {
        return quoted_pair(renderer, catalog, ids, keyword_grant, keyword, activation);
    };
    if activation.kind != AbilityKind::Activated {
        return Ok(None);
    }
    if let Some(RulesTextToken::Text(text)) = keyword_tokens.first_mut() {
        *text = text.replacen("Ward", "ward", 1);
    }
    let mut activation_tokens = renderer.render_ability(activation)?.tokens;
    if let Some(source_type) = super::fragments::object_subject_card_type(catalog, face) {
        let target_type = match activation_grant.selector.permanent_types.as_slice() {
            [kind] => Some(*kind),
            [] => None,
            _ => return Ok(None),
        };
        super::render::resolution::granted_source::replace_source_subject(
            &mut activation_tokens,
            source_type,
            target_type,
            catalog.registries.subtypes.id_for("Aura"),
        );
    }
    let mut tokens =
        super::static_render::static_subject(catalog, Some(&keyword_grant.selector), true)?.0;
    tokens.push(RulesTextToken::Text(" has ".to_owned()));
    tokens.extend(keyword_tokens);
    tokens.push(RulesTextToken::Text(" and \"".to_owned()));
    tokens.extend(activation_tokens);
    tokens.push(RulesTextToken::Text("\"".to_owned()));
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens,
    }))
}

fn quoted_pair(
    renderer: &RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
    contribution: &StaticContribution,
    first: &AbilityDefinition,
    second: &AbilityDefinition,
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let face = renderer
        .ability_source(first.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let (mut tokens, singular) =
        super::static_render::static_subject(catalog, Some(&contribution.selector), true)?;
    if !singular || first.owner != second.owner {
        return Ok(None);
    }
    let mut first_tokens = renderer.render_granted_body(face, &contribution.selector, first)?;
    if first.kind == AbilityKind::Static
        && let Some(RulesTextToken::Text(text)) = first_tokens.last_mut()
        && text.ends_with('.')
    {
        text.pop();
    }
    tokens.push(RulesTextToken::Text(" has \"".into()));
    tokens.extend(first_tokens);
    tokens.push(RulesTextToken::Text("\" and \"".into()));
    tokens.extend(renderer.render_granted_body(face, &contribution.selector, second)?);
    tokens.push(RulesTextToken::Text("\"".into()));
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens,
    }))
}
