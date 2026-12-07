use vizier_rules::{Operation, Ruleset, work_price};

use super::EvaluationError;

pub(in crate::game) fn operation_work(
    ruleset: &Ruleset,
    operation: &Operation,
) -> Result<u64, EvaluationError> {
    work_price::operation(ruleset.native_registry(), operation).map_err(|error| match error {
        work_price::Error::Overflow => EvaluationError::IntegerOverflow,
        work_price::Error::UnknownNative(id) => EvaluationError::UnregisteredNative(id),
    })
}
