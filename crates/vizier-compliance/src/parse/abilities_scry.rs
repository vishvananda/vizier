use super::super::{ComplianceError, Statement, invalid_at, proto, token_integer};
use super::{integer_value, operation};

pub(super) fn parse(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 3 {
        return Err(invalid_at(&ability.span, "scry requires one count"));
    }
    let count = token_integer(ability.head.get(2))
        .filter(|count| *count > 0)
        .ok_or_else(|| invalid_at(&ability.span, "scry count must be positive"))?;
    Ok(operation("scry", vec![integer_value(count)]))
}
