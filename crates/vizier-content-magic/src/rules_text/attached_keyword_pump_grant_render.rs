use crate::{
    AbilityDefId, AbilityKind, DefinitionCatalog, GrantedKeyword, RulesTextBlock,
    RulesTextBlockSource, RulesTextErrorKind, RulesTextToken, StaticObjectRelation,
    StaticOperation, decode_static_operations,
};

pub(super) fn render(
    renderer: &super::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let [power_toughness, grant, nested_ids @ ..] = ids else {
        return Ok(None);
    };
    let first = catalog
        .ability(*power_toughness)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let granted = catalog
        .ability(*grant)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    if first.kind != AbilityKind::Static
        || granted.kind != AbilityKind::Static
        || first.static_contributions.is_empty()
        || granted.static_contributions.len() != 1
        || first.owner != granted.owner
        || first.ordinal != granted.ordinal
    {
        return Ok(None);
    }
    let power_contribution = &first.static_contributions[0];
    let grant_contribution = &granted.static_contributions[0];
    if first.static_contributions.iter().any(|contribution| {
        contribution.condition.is_some() || contribution.selector != power_contribution.selector
    }) || grant_contribution.condition.is_some()
        || power_contribution.selector != grant_contribution.selector
        || power_contribution.selector.object_relation != StaticObjectRelation::AttachedToSource
    {
        return Ok(None);
    }
    let Some(creature_type) = catalog.registries.card_types.id_for("Creature") else {
        return Ok(None);
    };
    if power_contribution.selector.permanent_types != [creature_type] {
        return Ok(None);
    }
    let Some(grant_program) = catalog.program(grant_contribution.program) else {
        return Ok(None);
    };
    let mut power_operations = Vec::new();
    for contribution in &first.static_contributions {
        let Some(program) = catalog.program(contribution.program) else {
            return Ok(None);
        };
        let Ok(decoded) = decode_static_operations(program) else {
            return Ok(None);
        };
        power_operations.extend(decoded);
    }
    let (power, toughness, keyword) = if let [
        StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword: Some(keyword),
        },
    ] = power_operations.as_slice()
    {
        (*power, *toughness, *keyword)
    } else if let [
        StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword: None,
        },
        StaticOperation::GrantSelectedKeyword(keyword),
    ] = power_operations.as_slice()
    {
        (*power, *toughness, *keyword)
    } else {
        return Ok(None);
    };
    let Ok(grant_operations) = decode_static_operations(grant_program) else {
        return Ok(None);
    };
    let [
        StaticOperation::GrantAbility {
            ordinal,
            only_if_no_rampage: false,
            independent: false,
        },
    ] = grant_operations.as_slice()
    else {
        return Ok(None);
    };
    if nested_ids.iter().any(|id| {
        catalog.ability(*id).is_none_or(|nested| {
            nested.owner != granted.owner
                || nested.ordinal != *ordinal
                || !matches!(nested.kind, AbilityKind::Activated | AbilityKind::Triggered)
        })
    }) {
        return Ok(None);
    }
    let granted_tokens =
        renderer.render_granted_ability_with_pump(granted, Some((power, toughness)))?;
    let Some(tokens) = pump_keyword_grant_tokens(keyword, &granted_tokens) else {
        return Ok(None);
    };
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens,
    }))
}

fn pump_keyword_grant_tokens(
    keyword: GrantedKeyword,
    granted: &[RulesTextToken],
) -> Option<Vec<RulesTextToken>> {
    let keyword = keyword.oracle_name().to_ascii_lowercase();
    let marker = " and has \"";
    let mut tokens = granted.to_vec();
    let (token_index, text_index) = tokens.iter().enumerate().find_map(|(index, token)| {
        if let RulesTextToken::Text(text) = token {
            text.find(marker).map(|offset| (index, offset))
        } else {
            None
        }
    })?;
    if let RulesTextToken::Text(text) = &mut tokens[token_index] {
        text.replace_range(
            text_index..text_index + marker.len(),
            &format!(" and has {keyword} and \""),
        );
    }
    Some(tokens)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::pump_keyword_grant_tokens;
    use crate::{GrantedKeyword, RulesTextToken};

    pub(crate) fn attached_pump_keyword_and_granted_trigger_render_as_one_clause() {
        let granted = [
            RulesTextToken::Text("Enchanted creature".to_owned()),
            RulesTextToken::Text(" gets +1/+0 and has \"".to_owned()),
            RulesTextToken::Text("Whenever this creature attacks, draw a card.".to_owned()),
            RulesTextToken::Text("\"".to_owned()),
        ];
        assert_eq!(
            pump_keyword_grant_tokens(GrantedKeyword::Flying, &granted),
            Some(vec![
                RulesTextToken::Text("Enchanted creature".to_owned()),
                RulesTextToken::Text(" gets +1/+0 and has flying and \"".to_owned()),
                RulesTextToken::Text("Whenever this creature attacks, draw a card.".to_owned()),
                RulesTextToken::Text("\"".to_owned()),
            ])
        );
    }
}
