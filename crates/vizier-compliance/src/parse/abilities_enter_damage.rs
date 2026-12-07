use super::{
    ComplianceError, Statement, integer_value, invalid_at, operation, proto, rule_key_value,
    token_integer, token_word,
};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() != 6
        || token_word(head.first()) != Some("trigger")
        || token_word(head.get(1)) != Some("source_enters")
        || token_word(head.get(2)) != Some("effect")
        || token_word(head.get(3)) != Some("deal_damage")
    {
        return Ok(None);
    }
    let recipient = token_word(head.get(4))
        .filter(|value| {
            matches!(
                *value,
                "target"
                    | "target_creature"
                    | "target_player_or_planeswalker"
                    | "target_opponent"
                    | "source_controller"
                    | "each_opponent"
            )
        })
        .ok_or_else(|| invalid_at(&ability.span, "unsupported entry damage recipient"))?;
    let amount = token_integer(head.get(5))
        .filter(|value| *value > 0)
        .ok_or_else(|| invalid_at(&ability.span, "entry damage amount must be positive"))?;
    Ok(Some(super::ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "source_entry_damage",
            vec![rule_key_value(recipient), integer_value(amount)],
        )],
    )))
}
