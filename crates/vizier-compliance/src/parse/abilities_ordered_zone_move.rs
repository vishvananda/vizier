use super::{card_type_value, operation, rule_key_value};
use crate::parse::{ComplianceError, Statement, invalid_at, proto, token_word};

const OPERATION: &str = "move_target_player_zone_cards_in_chosen_order";

pub(super) fn parse(ability: &Statement) -> Result<Option<proto::TypedOperation>, ComplianceError> {
    if token_word(ability.head.get(1)) != Some(OPERATION) {
        return Ok(None);
    }
    if ability.head.len() < 5 {
        return Err(invalid_at(
            &ability.span,
            "ordered move requires source, destination, and card type",
        ));
    }
    let source = token_word(ability.head.get(2))
        .ok_or_else(|| invalid_at(&ability.span, "ordered move requires a source zone"))?;
    let destination = token_word(ability.head.get(3))
        .ok_or_else(|| invalid_at(&ability.span, "ordered move requires a destination zone"))?;
    let card_types = ability.head[4..]
        .iter()
        .map(|token| {
            token_word(Some(token))
                .map(|value| card_type_value(value.to_owned()))
                .ok_or_else(|| invalid_at(&ability.span, "ordered move requires card types"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut operands = vec![rule_key_value(source), rule_key_value(destination)];
    operands.extend(card_types);
    Ok(Some(operation(OPERATION, operands)))
}
