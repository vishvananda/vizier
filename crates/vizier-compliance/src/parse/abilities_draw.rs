//! Local typed draw spells and a controller draw after an existing primary effect.

use super::{
    ComplianceError, Statement, integer_value, invalid_at, operation, proto, rule_key_value,
    token_integer, token_word,
};

pub(super) fn parse(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    let key = token_word(ability.head.get(1)).unwrap_or_default();
    if key == "cantrip" {
        let mut primary = ability.clone();
        primary.head.remove(1);
        let key = token_word(primary.head.get(1))
            .ok_or_else(|| invalid_at(&ability.span, "cantrip needs a primary effect"))?;
        let parsed = match key {
            "pump_until_end_of_turn" => super::parse_pump(&primary)?,
            "deal_damage" => super::parse_damage(&primary)?,
            _ => {
                return Err(invalid_at(
                    &ability.span,
                    "unsupported cantrip primary effect",
                ));
            }
        };
        return Ok(operation(
            "cantrip",
            [vec![rule_key_value(&parsed.operation_key)], parsed.operands].concat(),
        ));
    }
    if ability.head.len() != 3 {
        return Err(invalid_at(&ability.span, "draw requires one count"));
    }
    let count = if token_word(ability.head.get(2)) == Some("chosen_x") {
        rule_key_value("chosen_x")
    } else {
        integer_value(
            token_integer(ability.head.get(2))
                .filter(|count| *count > 0)
                .ok_or_else(|| invalid_at(&ability.span, "draw count must be positive"))?,
        )
    };
    Ok(operation(key, vec![count]))
}
