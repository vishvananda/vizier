use super::{
    ComplianceError, Statement, integer_value, invalid_at, operation, proto, token_integer,
};

pub(super) fn parse(ability: &Statement) -> Result<proto::TypedOperation, ComplianceError> {
    if ability.head.len() != 3 {
        return Err(invalid_at(
            &ability.span,
            "surveil requires one positive count",
        ));
    }
    let count = token_integer(ability.head.get(2))
        .filter(|count| *count > 0)
        .ok_or_else(|| invalid_at(&ability.span, "surveil count must be positive"))?;
    Ok(operation("surveil", vec![integer_value(count)]))
}
