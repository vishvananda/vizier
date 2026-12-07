use super::{ComplianceError, Statement, invalid_at, proto, token_integer, token_word};

pub(super) fn parse_spell(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 6
        || token_word(ability.head.get(2)) != Some("chosen_x")
        || token_word(ability.head.get(3)) != Some("extra_target_cost")
        || token_word(ability.head.get(4)) != Some("generic")
    {
        return Err(invalid_at(
            &ability.span,
            "evenly divided damage requires chosen X and a generic extra-target cost",
        ));
    }
    let cost = token_integer(ability.head.get(5))
        .filter(|cost| *cost > 0)
        .ok_or_else(|| invalid_at(&ability.span, "extra-target cost must be positive"))?;
    Ok(super::abilities::operation(
        "deal_damage_divided_evenly",
        vec![
            super::abilities::rule_key_value("chosen_x"),
            super::abilities::integer_value(cost),
        ],
    ))
}
