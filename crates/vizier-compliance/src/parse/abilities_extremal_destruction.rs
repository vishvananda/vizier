use super::{
    Statement, ability_definition, boolean_value, card_type_value, invalid_at, operation, proto,
    rule_key_value, token_word,
};

pub(super) fn parse_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, crate::ComplianceError> {
    let head = &ability.head;
    if token_word(head.get(1)) != Some("upkeep") || token_word(head.get(2)) != Some("destroy_one") {
        return Ok(None);
    }
    if head.len() != 11
        || token_word(head.get(3)) != Some("extremum")
        || token_word(head.get(4)) != Some("least_power")
        || token_word(head.get(5)) != Some("card_type")
        || token_word(head.get(7)) != Some("regeneration")
        || token_word(head.get(9)) != Some("optional")
    {
        return Err(invalid_at(
            &ability.span,
            "upkeep destruction requires extremum, card type, regeneration, and optional fields",
        ));
    }
    let card_type = token_word(head.get(6))
        .ok_or_else(|| invalid_at(&ability.span, "upkeep destruction card type is required"))?;
    let regeneration_allowed = parse_boolean(ability, 8, "regeneration")?;
    let optional = parse_boolean(ability, 10, "optional")?;
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "upkeep_choose_destroy_extremal",
            vec![
                card_type_value(card_type.to_owned()),
                rule_key_value("least_power"),
                boolean_value(regeneration_allowed),
                boolean_value(optional),
            ],
        )],
    )))
}

fn parse_boolean(
    ability: &Statement,
    index: usize,
    field: &str,
) -> Result<bool, crate::ComplianceError> {
    match token_word(ability.head.get(index)) {
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        _ => Err(invalid_at(
            &ability.span,
            format!("upkeep destruction {field} must be true or false"),
        )),
    }
}
