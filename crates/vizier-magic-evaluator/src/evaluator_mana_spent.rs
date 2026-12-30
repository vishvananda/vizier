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
    let count = if mask == vizier_rules::TOTAL_MANA_SPENT_SELECTOR {
        queries.spell_mana_total()
    } else if mask == vizier_rules::SNOW_MANA_SPENT_SELECTOR {
        queries.spell_snow_mana_spent()
    } else {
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
        queries.spell_mana_spent(color)
    }
    .ok_or(EvaluationError::MissingStateQuery(kind))?;
    registers.insert(out.index, RuntimeValue::Int(count));
    Ok(())
}

/// Store the distinct-color count for the payment on the resolving stack object.
pub(super) fn colors(
    out: Register,
    kind: QueryKind,
    count: Option<i64>,
    registers: &mut RegisterFile,
) -> Result<(), EvaluationError> {
    let count = count.ok_or(EvaluationError::MissingStateQuery(kind))?;
    registers.insert(out.index, RuntimeValue::Int(count));
    Ok(())
}
