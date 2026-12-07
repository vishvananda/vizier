//! Answer the issued elective-cost offer before the host binds target aliases.
use super::{
    ComplianceError, Driver, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PlayerId,
    proto,
};

impl Driver {
    pub(super) fn announce_teamwork(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        command_id: vizier_core::ClientCommandId,
        choices: Option<&proto::ChoiceSet>,
        outcome: MagicOutcome,
    ) -> Result<(MagicOutcome, bool), ComplianceError> {
        let MagicOutcome::SuspendedPayment(payment) = &outcome else {
            return Ok((outcome, false));
        };
        if !payment.teamwork_available.precedes_targets() {
            return Ok((outcome, false));
        }
        let paid = choices.is_some_and(|choices| {
            choices.choices.iter().any(|choice| {
                choice.occurrence == 0
                    && matches!(
                        choice.value.as_ref().and_then(|value| value.kind.as_ref()),
                        Some(proto::value::Kind::Boolean(true))
                    )
            })
        });
        let command = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: if paid {
                ManaPaymentChoice::Teamwork
            } else {
                ManaPaymentChoice::auto_pay()
            },
        };
        Ok((
            self.submit(engine, Self::meta(engine, actor, command_id), command)?,
            true,
        ))
    }
}
