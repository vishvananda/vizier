use super::{
    ComplianceError, Driver, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PlayerId,
    proto,
};
use vizier_core::ClientCommandId;

impl Driver {
    pub(super) fn elect_replicate(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        command: ClientCommandId,
        choices: Option<&proto::ChoiceSet>,
        mut payment: vizier_magic::PendingManaPaymentDecision,
    ) -> Result<MagicOutcome, ComplianceError> {
        for (ordinal, ability) in payment.replicate_available.clone().into_iter().enumerate() {
            let count = choices
                .and_then(|choices| {
                    choices
                        .choices
                        .iter()
                        .find(|c| usize::try_from(c.occurrence).ok() == Some(ordinal))
                })
                .and_then(|choice| choice.value.as_ref())
                .and_then(|value| match &value.kind {
                    Some(proto::value::Kind::Integer(count)) => u32::try_from(*count).ok(),
                    _ => None,
                })
                .unwrap_or(0);
            if count > u32::from(vizier_content_magic::MAXIMUM_BOUNDED_ITEMS) {
                return Err(ComplianceError::invalid(
                    "replicate count exceeds bounded copies",
                ));
            }
            for _ in 0..count {
                let outcome = self.submit(
                    engine,
                    Self::meta(engine, actor, command),
                    MagicCommand::ChoosePayment {
                        decision_id: payment.id,
                        decision_revision: payment.expected_revision,
                        choice: ManaPaymentChoice::Replicate { ability },
                    },
                )?;
                let MagicOutcome::SuspendedPayment(next) = outcome else {
                    return Ok(outcome);
                };
                payment = next;
            }
        }
        Ok(MagicOutcome::SuspendedPayment(payment))
    }
}
