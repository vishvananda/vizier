use super::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
};

pub(super) fn block(
    catalog: &crate::DefinitionCatalog,
    face: &crate::FaceDefinition,
    policy: ReminderPolicy,
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let Some(cost) = face.kicker_cost else {
        return Ok(None);
    };
    if !face.kicker_additional_costs.is_empty() {
        let mut tokens = vec![RulesTextToken::Text("Kicker\u{2014}".to_owned())];
        // "Kicker—{2}{R}, Sacrifice a land": the mana comes first.
        if catalog
            .cost(cost.mana_cost)
            .is_some_and(|mana| !mana.symbols.is_empty())
        {
            tokens.extend(super::super::fragments::mana_cost_tokens(
                catalog,
                cost.mana_cost,
            )?);
            tokens.push(RulesTextToken::Text(", ".to_owned()));
        }
        tokens.extend(super::super::fragments::additional_cost_tokens(
            catalog,
            &face.kicker_additional_costs,
        )?);
        tokens.push(RulesTextToken::Text(".".to_owned()));
        return Ok(Some(RulesTextBlock {
            source: RulesTextBlockSource::Kicker(face.id),
            tokens,
        }));
    }
    let mut tokens = vec![RulesTextToken::Text(
        (if cost.repeatable {
            "Multikicker "
        } else {
            "Kicker "
        })
        .to_owned(),
    )];
    tokens.extend(costs(catalog, cost)?);
    if policy == ReminderPolicy::Standard {
        tokens.push(RulesTextToken::Text(
            " (You may pay an additional ".to_owned(),
        ));
        tokens.extend(costs(catalog, cost)?);
        tokens.push(RulesTextToken::Text(
            (if cost.repeatable {
                " any number of times as you cast this spell.)"
            } else {
                " as you cast this spell.)"
            })
            .to_owned(),
        ));
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::Kicker(face.id),
        tokens,
    }))
}

/// The printed cost, or both costs of "Kicker A and/or B".
fn costs(
    catalog: &crate::DefinitionCatalog,
    cost: crate::KickerCost<crate::CostExprId>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut tokens = super::super::fragments::mana_cost_tokens(catalog, cost.mana_cost)?;
    if let Some(second) = cost.second {
        tokens.push(RulesTextToken::Text(" and/or ".to_owned()));
        tokens.extend(super::super::fragments::mana_cost_tokens(catalog, second)?);
    }
    Ok(tokens)
}
