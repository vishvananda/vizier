//! Numeric queries over an explicitly retained object incarnation.
use super::{EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, int_value, object_value};
use vizier_rules::{QueryKind, Register};

pub(super) fn evaluate(
    queries: &dyn RuntimeQueries,
    out: Register,
    kind: QueryKind,
    inputs: &[Register],
    registers: &mut RegisterFile,
) -> Result<bool, EvaluationError> {
    let value = match (kind, inputs) {
        (QueryKind::ObjectManaValue, [object]) => {
            queries.object_mana_value(object_value(registers, object.index)?)
        }
        (QueryKind::SpellAnnouncedX, [object]) => {
            queries.spell_announced_x(object_value(registers, object.index)?)
        }
        (QueryKind::ObjectTimesKicked, [object]) => {
            queries.object_times_kicked(object_value(registers, object.index)?)
        }
        (QueryKind::ObjectPower, [object]) => {
            queries.object_power(object_value(registers, object.index)?)
        }
        (QueryKind::ObjectToughness, [object]) => {
            queries.object_toughness(object_value(registers, object.index)?)
        }
        (QueryKind::EmergeSacrificeToughness, [object, otherwise]) => queries
            .emerge_sacrifice_toughness(
                object_value(registers, object.index)?,
                int_value(registers, otherwise.index)?,
            ),
        _ => return Ok(false),
    }
    .ok_or(EvaluationError::MissingStateQuery(kind))?;
    registers.insert(out.index, RuntimeValue::Int(value));
    Ok(true)
}
