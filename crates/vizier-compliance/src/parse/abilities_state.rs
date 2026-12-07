use super::super::{ComplianceError, Statement, invalid_at, proto, token_word};
use super::{ability_definition, card_type_value, operation, subtype_value};

pub(super) fn parse_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() == 5
        && token_word(head.get(1)) == Some("state_no_controlled_subtype")
        && token_word(head.get(3)) == Some("effect")
        && token_word(head.get(4)) == Some("sacrifice_source")
    {
        let subtype = token_word(head.get(2))
            .ok_or_else(|| invalid_at(&ability.span, "state trigger subtype is required"))?;
        return Ok(Some(ability_definition(
            format!("trigger_{ordinal}"),
            proto::AbilityKind::Triggered,
            Vec::new(),
            vec![operation(
                "state_no_controlled_subtype_sacrifice_source",
                vec![subtype_value(subtype.to_owned())],
            )],
        )));
    }
    if head.len() != 6
        || !matches!(
            token_word(head.get(1)),
            Some("state_no_controlled" | "state_no_permanents")
        )
        || token_word(head.get(2)) != Some("card_type")
        || token_word(head.get(4)) != Some("effect")
        || token_word(head.get(5)) != Some("sacrifice_source")
    {
        return Ok(None);
    }
    let card_type = token_word(head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "state trigger card type is required"))?;
    let operation_key = match token_word(head.get(1)) {
        Some("state_no_controlled") => "state_no_controlled_card_type_sacrifice_source",
        Some("state_no_permanents") => "state_no_permanents_sacrifice_source",
        _ => unreachable!("state trigger form was matched"),
    };
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            operation_key,
            vec![card_type_value(card_type.to_owned())],
        )],
    )))
}
