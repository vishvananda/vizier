use super::abilities::{ability_definition, integer_value, operation};
use super::{ComplianceError, Statement, invalid_at, proto, token_integer, token_word};

pub(super) fn parse(
    ability: &Statement,
    ordinal: usize,
) -> Result<Option<proto::AbilityDefinition>, ComplianceError> {
    let head = &ability.head;
    let operation_key = match token_word(head.get(1)) {
        Some("source_attacks") => "source_attacks_self_pump_until_end_of_turn",
        Some("source_blocks_or_becomes_blocked") => {
            "source_combat_block_self_pump_until_end_of_turn"
        }
        _ => return Ok(None),
    };
    if token_word(head.get(2)) != Some("self_pump_until_end_of_turn") {
        return Ok(None);
    }
    if head.len() != 5 || ability.children.is_some() {
        return Err(invalid_at(
            &ability.span,
            "attack pump needs two signed changes",
        ));
    }
    let power = token_integer(head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "attack pump power must be an integer"))?;
    let toughness = token_integer(head.get(4))
        .ok_or_else(|| invalid_at(&ability.span, "attack pump toughness must be an integer"))?;
    Ok(Some(ability_definition(
        format!("trigger_{ordinal}"),
        proto::AbilityKind::Triggered,
        Vec::new(),
        vec![operation(
            operation_key,
            vec![integer_value(power), integer_value(toughness)],
        )],
    )))
}
