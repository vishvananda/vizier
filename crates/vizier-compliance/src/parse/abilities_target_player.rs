use super::{ComplianceError, Statement, invalid_at, proto, token_word};

pub(super) fn parse(
    ability: &Statement,
    operation_key: &str,
) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 4
        || token_word(ability.head.get(2)) != Some("target")
        || token_word(ability.head.get(3)) != Some("player")
    {
        return Err(invalid_at(
            &ability.span,
            format!("{operation_key} requires target player"),
        ));
    }
    Ok(super::operation(operation_key, Vec::new()))
}
