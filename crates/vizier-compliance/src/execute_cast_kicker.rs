//! Fixture casting choices can elect a repeatable kicker cost an integer number of times.
use super::{ComplianceError, Driver, PlayerId, proto};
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

/// The election that a `true` answer makes on an open spell payment. The
/// optional costs are announced before the targets (rule 601.2b), but the
/// engine takes them on the payment (rules 601.2f and 702.27a).
pub(super) fn election(
    payment: &vizier_magic::PendingManaPaymentDecision,
) -> vizier_magic::ManaPaymentChoice {
    use vizier_magic::ManaPaymentChoice;
    if payment.teamwork_available.is_available() {
        ManaPaymentChoice::Teamwork
    } else if payment.bargain_available.is_available() {
        ManaPaymentChoice::Bargain
    } else if payment.buyback_available {
        ManaPaymentChoice::Buyback
    } else {
        ManaPaymentChoice::Kick
    }
}

impl Driver {
    /// The player whose next line answers `true` after another player's
    /// line. Such a line can elect an optional cost of a spell whose target
    /// that other player chose.
    pub(super) fn election_after_an_opponent(
        &self,
        action: &proto::Action,
        next: &proto::Action,
    ) -> Option<PlayerId> {
        let Some(proto::action::Kind::Choose(choice)) = &next.kind else {
            return None;
        };
        let value = choice.value.as_ref()?.kind.as_ref()?;
        let chose = matches!(&action.kind, Some(proto::action::Kind::Choose(_)));
        ((chose || next.actor != action.actor) && *value == proto::value::Kind::Boolean(true))
            .then(|| self.players.get(next.actor.as_deref()?).copied())?
    }
}
