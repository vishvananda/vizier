use super::{ComplianceError, Statement, abilities, invalid_at, proto, token_integer, token_word};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() != 8
        || token_word(head.get(1)) != Some("opponent_permanent_becomes_tapped")
        || token_word(head.get(2)) != Some("subtype")
        || token_word(head.get(4)) != Some("effect")
        || token_word(head.get(5)) != Some("gain_life")
        || token_word(head.get(6)) != Some("source_controller")
    {
        return Ok(None);
    }
    let subtype = token_word(head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "tap trigger subtype is required"))?;
    let amount = token_integer(head.get(7))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "trigger life amount must be positive"))?;
    Ok(Some(abilities::ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![abilities::operation(
            "opponent_permanent_tapped_controller_gain_life",
            vec![
                proto::Value {
                    kind: Some(proto::value::Kind::Subtype(subtype.to_owned())),
                },
                abilities::integer_value(amount),
            ],
        )],
    )))
}
