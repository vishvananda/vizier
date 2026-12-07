//! Execute the typed actual-payment query without expanding the main evaluator.
use super::{EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, int_value};
use vizier_rules::{QueryKind, Register};

pub(super) fn evaluate(
    queries: &dyn RuntimeQueries,
    out: Register,
    color: Register,
    registers: &mut RegisterFile,
) -> Result<(), EvaluationError> {
    let kind = QueryKind::SpellManaSpent;
    let mask = int_value(registers, color.index)?;
    let color = if mask == 0 {
        None
    } else {
        Some(
            u8::try_from(mask)
                .ok()
                .and_then(vizier_content_magic::ManaColor::from_runtime_bit)
                .ok_or(EvaluationError::MissingStateQuery(kind))?,
        )
    };
    let count = queries
        .spell_mana_spent(color)
        .ok_or(EvaluationError::MissingStateQuery(kind))?;
    registers.insert(out.index, RuntimeValue::Int(count));
    Ok(())
}
