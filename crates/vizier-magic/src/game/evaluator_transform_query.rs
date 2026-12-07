//! Boolean query for the canonical source transformation guard.
use super::{EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, target_value};
use vizier_rules::{QueryKind, Register};

pub(super) fn evaluate(
    queries: &dyn RuntimeQueries,
    out: Register,
    kind: QueryKind,
    inputs: &[Register],
    registers: &mut RegisterFile,
) -> Result<bool, EvaluationError> {
    let (QueryKind::SourceCanTransform, [target]) = (kind, inputs) else {
        return Ok(false);
    };
    let allowed = queries
        .source_can_transform(target_value(registers, target.index)?)
        .ok_or(EvaluationError::MissingStateQuery(kind))?;
    registers.insert(out.index, RuntimeValue::Bool(allowed));
    Ok(true)
}
