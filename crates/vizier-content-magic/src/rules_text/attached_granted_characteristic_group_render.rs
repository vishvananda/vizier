use super::{
    RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextRenderer, RulesTextToken,
};
use crate::{
    AbilityDefId, AbilityDefinition, AbilityKind, DefinitionCatalog, StaticContribution,
    StaticObjectRelation, StaticOperation, decode_static_operation,
};

fn attached_static(
    catalog: &DefinitionCatalog,
    id: AbilityDefId,
) -> Option<(&StaticContribution, &AbilityDefinition, StaticOperation)> {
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
    let operation = decode_static_operation(catalog.program(contribution.program)?).ok()?;
    Some((contribution, ability, operation))
}

fn conjunction(operation: &StaticOperation) -> Option<&'static str> {
    match operation {
        StaticOperation::ModifyPowerToughness { keyword: None, .. } => Some(" and has \""),
        StaticOperation::GrantSelectedKeyword(_) => Some(" and \""),
        _ => None,
    }
}

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let [characteristic_id, grant_id] = ids else {
        return Ok(None);
    };
    let Some((characteristic, characteristic_ability, operation)) =
        attached_static(catalog, *characteristic_id)
    else {
        return Ok(None);
    };
    let Some((
        grant,
        grant_ability,
        StaticOperation::GrantAbility {
            ordinal,
            independent: false,
            only_if_no_rampage: false,
        },
    )) = attached_static(catalog, *grant_id)
    else {
        return Ok(None);
    };
    if characteristic_ability.owner != grant_ability.owner
        || characteristic.selector != grant.selector
    {
        return Ok(None);
    }
    let Some(conjunction) = conjunction(&operation) else {
        return Ok(None);
    };
    let nested_id = catalog
        .ability_on_owner(grant_ability.owner, ordinal)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let nested = catalog
        .ability(nested_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    if !matches!(nested.kind, AbilityKind::Activated | AbilityKind::Triggered) {
        return Ok(None);
    }
    let mut characteristic_tokens = renderer.render_ability(characteristic_ability)?.tokens;
    let Some(RulesTextToken::Text(last)) = characteristic_tokens.last_mut() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached characteristic rendering terminator",
        ));
    };
    if !last.ends_with('.') {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached characteristic sentence",
        ));
    }
    last.pop();
    characteristic_tokens.push(RulesTextToken::Text(conjunction.to_owned()));
    characteristic_tokens.extend(renderer.render_ability(nested)?.tokens);
    characteristic_tokens.push(RulesTextToken::Text("\"".to_owned()));
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens: characteristic_tokens,
    }))
}
