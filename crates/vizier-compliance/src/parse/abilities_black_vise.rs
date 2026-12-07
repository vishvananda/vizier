use super::{
    Statement, ability_definition, integer_value, invalid_at, operation, proto, token_integer,
    token_word,
};

pub(super) fn parse_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, crate::ComplianceError> {
    let head = &ability.head;
    if head.len() != 6
        || token_word(head.get(1)) != Some("upkeep")
        || token_word(head.get(2)) != Some("chosen_player")
        || token_word(head.get(3)) != Some("effect")
        || token_word(head.get(4)) != Some("deal_damage_cards_in_hand_minus")
    {
        return Ok(None);
    }
    let minus = token_integer(head.get(5))
        .filter(|value| *value >= 0)
        .ok_or_else(|| invalid_at(&ability.span, "hand damage subtraction cannot be negative"))?;
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "chosen_player_upkeep_damage_cards_in_hand_minus",
            vec![integer_value(minus)],
        )],
    )))
}
