use crate::state::ManaKind;

use super::EvaluationError;

pub(in crate::game) fn mana_kind(value: i64) -> Result<ManaKind, EvaluationError> {
    match value {
        0 => Ok(ManaKind::White),
        1 => Ok(ManaKind::Blue),
        2 => Ok(ManaKind::Black),
        3 => Ok(ManaKind::Red),
        4 => Ok(ManaKind::Green),
        5 => Ok(ManaKind::Colorless),
        _ => Err(EvaluationError::InvalidManaKind(value)),
    }
}

pub(super) fn positive_mana_amount(value: i64) -> Result<u32, EvaluationError> {
    u32::try_from(value)
        .ok()
        .filter(|amount| *amount > 0)
        .ok_or(EvaluationError::InvalidManaAmount(value))
}
