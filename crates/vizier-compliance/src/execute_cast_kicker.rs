//! Fixture casting choices can elect a repeatable kicker cost an integer number of times.
use super::{ComplianceError, proto};
pub(super) fn elections(
    choices: Option<&proto::ChoiceSet>,
    payment: &vizier_magic::PendingManaPaymentDecision,
) -> Result<u32, ComplianceError> {
    let value = choices
        .and_then(|choices| choices.choices.iter().find(|choice| choice.occurrence == 0))
        .and_then(|choice| choice.value.as_ref())
        .and_then(|value| value.kind.as_ref());
    match value {
        Some(proto::value::Kind::Boolean(true)) => Ok(1),
        Some(proto::value::Kind::Integer(count))
            if payment.kicker_available
                && !payment.bargain_available.is_available()
                && !payment.buyback_available =>
        {
            u32::try_from(*count)
                .map_err(|_| ComplianceError::invalid("invalid kicker repetition count"))
        }
        _ => Ok(0),
    }
}

/// Whether the fixture elects the second kicker: choice 1 = true.
pub(super) fn second(choices: Option<&proto::ChoiceSet>) -> bool {
    choices
        .and_then(|choices| choices.choices.iter().find(|choice| choice.occurrence == 1))
        .and_then(|choice| choice.value.as_ref())
        .and_then(|value| value.kind.as_ref())
        == Some(&proto::value::Kind::Boolean(true))
}
