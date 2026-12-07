use super::{
    ComplianceError, Statement, card_type_value, integer_value, invalid_at, operation, proto,
    rule_key_value, token_integer, token_word, word_list,
};

pub(super) fn parse_move_target(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    let head = &ability.head;
    let Some(destination) = token_word(head.get(2)) else {
        return Err(invalid_at(
            &ability.span,
            "move target requires a destination",
        ));
    };
    let graveyard = head.get(3..6).is_some_and(|tokens| {
        tokens.iter().map(|token| token_word(Some(token))).eq([
            Some("from"),
            Some("your"),
            Some("graveyard"),
        ])
    });
    let count = if !graveyard && token_word(head.get(3)) == Some("count") {
        Some(
            token_integer(head.get(4))
                .filter(|count| *count >= 2)
                .ok_or_else(|| {
                    invalid_at(&ability.span, "fixed target count must be at least two")
                })?,
        )
    } else {
        None
    };
    let selector_start = if graveyard {
        6
    } else if count.is_some() {
        5
    } else {
        3
    };
    let card_types = if graveyard
        && token_word(head.get(selector_start)) == Some("any_card")
        && head.len() == selector_start + 1
    {
        None
    } else if token_word(head.get(selector_start)) == Some("card_type")
        && head.len() == selector_start + 2
    {
        Some(vec![
            token_word(head.get(selector_start + 1))
                .ok_or_else(|| invalid_at(&ability.span, "move target requires a card type"))?
                .to_owned(),
        ])
    } else if token_word(head.get(selector_start)) == Some("card_types") {
        Some(word_list(&head[selector_start + 1..], ability)?)
    } else {
        return Err(invalid_at(
            &ability.span,
            "unsupported local ability definition",
        ));
    };
    if card_types.as_ref().is_some_and(Vec::is_empty) {
        return Err(invalid_at(
            &ability.span,
            "move target requires at least one card type",
        ));
    }
    let mut operands = Vec::with_capacity(card_types.as_ref().map_or(3, |values| values.len() + 2));
    operands.push(rule_key_value(destination));
    if let Some(count) = count {
        operands.push(integer_value(count));
    }
    if graveyard {
        operands.push(rule_key_value("source_controller_graveyard"));
    }
    if let Some(card_types) = card_types {
        operands.extend(card_types.into_iter().map(card_type_value));
    } else {
        operands.push(rule_key_value("any_card"));
    }
    Ok(operation("move_target", operands))
}
