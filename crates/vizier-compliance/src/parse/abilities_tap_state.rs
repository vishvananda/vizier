use super::{
    ComplianceError, Statement, card_type_value, invalid_at, operation, proto, token_word,
    word_list,
};

pub(super) fn parse_tap_state_choice(
    ability: &Statement,
) -> Result<proto::TypedOperation, ComplianceError> {
    let head = &ability.head;
    if head.len() < 7
        || token_word(head.get(2)) != Some("target")
        || token_word(head.get(3)) != Some("card_types")
    {
        return Err(invalid_at(
            &ability.span,
            "tap-or-untap requires a target and one or more card types",
        ));
    }
    let operands = word_list(&head[4..], ability)?
        .into_iter()
        .map(card_type_value)
        .collect();
    Ok(operation("tap_or_untap", operands))
}
