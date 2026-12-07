use super::super::{ComplianceError, Statement, invalid_at, proto, token_integer, token_word};
use super::{ability_definition, card_type_value, integer_value, operation, subtype_value};

pub(super) fn parse_trigger(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    if head.len() != 10
        || token_word(head.get(1)) != Some("upkeep")
        || token_word(head.get(2)) != Some("sacrifice")
        || token_word(head.get(3)) != Some("card_type")
        || token_word(head.get(5)) != Some("conditional_subtype")
        || token_word(head.get(7)) != Some("effect")
        || token_word(head.get(8)) != Some("damage_controller")
    {
        return Ok(None);
    }
    let card_type = token_word(head.get(4))
        .ok_or_else(|| invalid_at(&ability.span, "sacrifice card type is required"))?;
    let subtype = token_word(head.get(6))
        .ok_or_else(|| invalid_at(&ability.span, "conditional subtype is required"))?;
    let amount = token_integer(head.get(9))
        .filter(|amount| *amount > 0)
        .ok_or_else(|| invalid_at(&ability.span, "conditional damage must be positive"))?;
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            "upkeep_sacrifice_permanent_conditional_subtype_damage",
            vec![
                card_type_value(card_type.to_owned()),
                subtype_value(subtype.to_owned()),
                integer_value(amount),
            ],
        )],
    )))
}
