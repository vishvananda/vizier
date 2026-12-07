//! Object-list choices stage explicit sacrifices for the pending payment.
use super::{ActionStatus, Driver, MagicEngine, PlayerId, proto};
use crate::ComplianceError;

impl Driver {
    pub(super) fn choose_payment_sacrifices(
        &mut self,
        engine: &MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
    ) -> Result<ActionStatus, ComplianceError> {
        let payment = self
            .pending_payment
            .as_ref()
            .ok_or_else(|| ComplianceError::invalid("no pending payment"))?;
        let source = self.object(engine, &action.source)?;
        let matches_source = match payment.subject {
            vizier_magic::PaymentSubject::Spell(object)
            | vizier_magic::PaymentSubject::ResolutionAbility(object) => object == source,
            vizier_magic::PaymentSubject::ActivatedAbility(activation) => {
                activation.source == source
            }
            vizier_magic::PaymentSubject::SpecialAction(_)
            | vizier_magic::PaymentSubject::CombatDeclaration => false,
        };
        if actor != payment.authority || !matches_source || action.occurrence != 0 {
            return Ok(ActionStatus::Rejected(
                "sacrifice choice does not match the pending payment".to_owned(),
            ));
        }
        let Some(proto::value::Kind::List(list)) =
            action.value.as_ref().and_then(|value| value.kind.as_ref())
        else {
            return Err(ComplianceError::invalid(
                "payment sacrifice requires an object list",
            ));
        };
        let objects = list
            .values
            .iter()
            .map(|value| match value.kind.as_ref() {
                Some(proto::value::Kind::Object(alias)) => self.object(engine, alias),
                _ => Err(ComplianceError::invalid(
                    "payment sacrifice requires object aliases",
                )),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if objects.iter().enumerate().any(|(index, object)| {
            objects[..index].contains(object) || !payment.sacrifices.contains(object)
        }) {
            return Ok(ActionStatus::Rejected(
                "chosen object cannot pay the additional cost".to_owned(),
            ));
        }
        let id = payment.id;
        let mut selection = self
            .staged_payment
            .take()
            .filter(|(decision, _)| *decision == id)
            .map(|(_, selection)| selection)
            .unwrap_or_default();
        selection.sacrifices = objects;
        self.staged_payment = Some((id, selection));
        Ok(ActionStatus::Suspended)
    }
}
