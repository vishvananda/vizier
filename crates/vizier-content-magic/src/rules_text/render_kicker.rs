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
    let mut tokens = vec![RulesTextToken::Text(
        (if cost.repeatable {
            "Multikicker "
        } else {
            "Kicker "
        })
        .to_owned(),
    )];
    tokens.extend(super::super::fragments::mana_cost_tokens(
        catalog,
        cost.mana_cost,
    )?);
    if policy == ReminderPolicy::Standard {
        tokens.push(RulesTextToken::Text(
            " (You may pay an additional ".to_owned(),
        ));
        tokens.extend(super::super::fragments::mana_cost_tokens(
            catalog,
            cost.mana_cost,
        )?);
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
