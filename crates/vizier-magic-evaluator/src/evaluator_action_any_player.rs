//! Evaluation for the bounded public sacrifice-or-damage offer.

use super::{
    ActionKind, EvaluationError, MAXIMUM_BOUNDED_ITEMS, ProgramEffect, Register, RegisterFile,
    bool_value, int_value, object_set_value, object_value,
};

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    use crate::payloads::BatchOptionalPaymentSpec as Spec;
    let (source, candidates, count, damage, batch) = match (kind, inputs) {
        (
            ActionKind::AnyPlayerMaySacrificePermanentsOrTakeDamage,
            [source, candidates, count, damage],
        ) => (source, candidates, count, damage, None),
        (
            ActionKind::BatchOptionalSacrificeOrDamage,
            [source, candidates, count, damage, scope, follow_up],
        ) => (
            source,
            candidates,
            count,
            damage,
            Some(Spec {
                opponents_only: bool_value(registers, scope.index)?,
                sacrifice_source: bool_value(registers, follow_up.index)?,
            }),
        ),
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    };
    let count = u16::try_from(int_value(registers, count.index)?)
        .ok()
        .filter(|count| *count <= MAXIMUM_BOUNDED_ITEMS && (batch.is_some() || *count > 0))
        .ok_or(EvaluationError::InvalidActionCount(int_value(
            registers,
            count.index,
        )?))?;
    let candidates = if count == 0 {
        &[][..]
    } else {
        object_set_value(registers, candidates.index)?
    };
    if candidates.len() > usize::from(item_bound) {
        return Err(EvaluationError::SelectionBoundExceeded {
            actual: candidates.len(),
            maximum: item_bound,
        });
    }
    let damage = int_value(registers, damage.index)?;
    if damage <= 0 {
        return Err(EvaluationError::InvalidActionCount(damage));
    }
    effects.push(ProgramEffect::AnyPlayerMaySacrificePermanentsOrTakeDamage {
        source: object_value(registers, source.index)?.clone(),
        candidates: candidates.to_vec(),
        count,
        damage,
        batch,
    });
    Ok(())
}
