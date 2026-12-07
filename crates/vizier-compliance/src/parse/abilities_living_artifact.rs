use super::{
    ComplianceError, Statement, ability_definition, integer_value, invalid_at, operation, proto,
    rule_key_value, token_integer, token_word,
};

pub(super) fn parse_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if token_word(head.get(1)) == Some("source_controller_is_dealt_damage") {
        if head.len() != 5
            || token_word(head.get(2)) != Some("effect")
            || token_word(head.get(3)) != Some("add_source_counters_equal_to_damage")
            || token_word(head.get(4)) != Some("vitality")
            || ability.children.is_some()
        {
            return Err(invalid_at(
                &ability.span,
                "controller-damage counter trigger requires a vitality counter",
            ));
        }
        return Ok(Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "controller_damage_add_source_counters",
                vec![rule_key_value("vitality")],
            )],
        )));
    }
    if token_word(head.get(1)) != Some("upkeep")
        || token_word(head.get(2)) != Some("source_controller")
        || token_word(head.get(3)) != Some("may_remove_source_counter_gain_life")
    {
        return Ok(None);
    }
    if head.len() != 6
        || token_word(head.get(4)) != Some("vitality")
        || token_integer(head.get(5)).is_none_or(|amount| amount <= 0)
        || ability.children.is_some()
    {
        return Err(invalid_at(
            &ability.span,
            "optional upkeep counter trigger requires vitality and a positive life amount",
        ));
    }
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "upkeep_optional_remove_source_counter_gain_life",
            vec![
                rule_key_value("vitality"),
                integer_value(token_integer(head.get(5)).expect("validated life amount")),
            ],
        )],
    )))
}
