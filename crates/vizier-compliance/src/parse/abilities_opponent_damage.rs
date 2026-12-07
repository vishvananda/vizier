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
        || token_word(head.get(2)) != Some("effect")
        || token_word(head.get(3)) != Some("deal_damage")
        || token_word(head.get(4)) != Some("target_opponent")
    {
        return Ok(None);
    }
    let source = token_word(head.get(1));
    if !matches!(
        source,
        Some(
            "other_creature_you_control_enters"
                | "other_villain_or_artifact_you_control_enters"
                | "player_second_spell"
        )
    ) {
        return Ok(None);
    }
    let amount = token_integer(head.get(5))
        .filter(|value| *value > 0)
        .ok_or_else(|| invalid_at(&ability.span, "opponent damage amount must be positive"))?;
    Ok(Some(super::ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "opponent_damage_trigger",
            vec![
                rule_key_value(source.expect("checked source")),
                integer_value(amount),
            ],
        )],
    )))
}
