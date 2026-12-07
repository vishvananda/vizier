use super::{
    ComplianceError, Statement, ability_definition, integer_value, invalid_at, operation, proto,
    token_integer, token_word,
};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() != 8
        || token_word(head.get(1)) != Some("source_enters")
        || token_word(head.get(2)) != Some("effect")
        || token_word(head.get(3)) != Some("pump_until_end_of_turn")
        || token_word(head.get(6)) != Some("target")
        || token_word(head.get(7)) != Some("creature")
    {
        return Ok(None);
    }
    let power = token_integer(head.get(4))
        .ok_or_else(|| invalid_at(&ability.span, "entry pump power must be an integer"))?;
    let toughness = token_integer(head.get(5))
        .ok_or_else(|| invalid_at(&ability.span, "entry pump toughness must be an integer"))?;
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "source_enters_pump_target_until_end_of_turn",
            vec![integer_value(power), integer_value(toughness)],
        )],
    )))
}
