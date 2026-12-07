use super::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
};

pub(super) fn block(
    catalog: &crate::DefinitionCatalog,
    face: &crate::FaceDefinition,
    policy: ReminderPolicy,
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let Some(buyback) = &face.buyback else {
        return Ok(None);
    };
    let mut tokens = vec![RulesTextToken::Text(
        if buyback.additional_costs.is_empty() {
            "Buyback "
        } else {
            "Buyback—"
        }
        .to_owned(),
    )];
    if buyback.additional_costs.is_empty() {
        tokens.extend(super::super::fragments::mana_cost_tokens(
            catalog,
            buyback.mana_cost,
        )?);
    } else {
        tokens.extend(super::super::fragments::additional_cost_tokens(
            catalog,
            &buyback.additional_costs,
        )?);
        tokens.push(RulesTextToken::Text(".".to_owned()));
    }
    if policy == ReminderPolicy::Standard {
        if buyback.additional_costs.is_empty() {
            tokens.push(RulesTextToken::Text(
                " (You may pay an additional ".to_owned(),
            ));
            tokens.extend(super::super::fragments::mana_cost_tokens(
                catalog,
                buyback.mana_cost,
            )?);
            tokens.push(RulesTextToken::Text(
                " as you cast this spell. If you do, put this card into your hand as it resolves.)"
                    .to_owned(),
            ));
        } else {
            tokens.push(RulesTextToken::Text(" (You may pay the buyback cost in addition to any other costs as you cast this spell. If you do, put this card into your hand as it resolves.)".to_owned()));
        }
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::Buyback(face.id),
        tokens,
    }))
}
