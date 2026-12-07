use super::{ComplianceError, Statement, abilities, invalid_at, proto, token_integer, token_word};

pub(super) fn parse_spell(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 4 || token_word(ability.head.get(2)) != Some("target") {
        return Err(invalid_at(
            &ability.span,
            "unsupported local ability definition",
        ));
    }
    let count = if token_word(ability.head.get(3)) == Some("chosen_x") {
        abilities::rule_key_value("chosen_x")
    } else {
        token_integer(ability.head.get(3))
            .map(abilities::integer_value)
            .ok_or_else(|| {
                invalid_at(
                    &ability.span,
                    "random discard count must be an integer or chosen_x",
                )
            })?
    };
    Ok(abilities::operation("random_discard", vec![count]))
}
