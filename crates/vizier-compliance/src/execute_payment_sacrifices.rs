//! Object-list choices stage explicit sacrifices for the pending payment.
use super::{ActionStatus, Driver, MagicCommand, MagicEngine, MagicOutcome, PlayerId, proto};
use crate::ComplianceError;
use vizier_core::ObjectId;
use vizier_magic::{PaymentPart, PendingManaPaymentDecision};

/// Whether each named object is offered after the ones before it. The engine
/// asks for the objects of one cost part after another (CR 601.2h), and the
/// pending list is the pool of the first open part only.
pub(super) fn offered_in_order(
    engine: &MagicEngine,
    payment: &PendingManaPaymentDecision,
    objects: &[ObjectId],
) -> bool {
    if objects
        .iter()
        .all(|object| payment.sacrifices.contains(object))
    {
        return true;
    }
    let mut preview = engine.clone();
    let mut offered = payment.sacrifices.clone();
    objects.iter().all(|object| {
        if !offered.contains(object) {
            return false;
        }
        let part = PaymentPart::Sacrifice(*object);
        let MagicOutcome::SuspendedPayment(next) = preview.stage_payment_for_fixture(part) else {
            return false;
        };
        offered = next.sacrifices;
        true
    })
}

/// A source named by the fixture is implicit only when the cost of the
/// ability moves its source: a sacrifice, an exile, a discard or cycling. An
/// unoffered source of another ability is an invalid explicit payment, not a
/// request to choose a different object.
pub(super) fn implicit_source_sacrifice(
    engine: &MagicEngine,
    payment: &PendingManaPaymentDecision,
    object: ObjectId,
) -> bool {
    let vizier_magic::PaymentSubject::ActivatedAbility(activation) = payment.subject else {
        return false;
    };
    activation.source == object
        && !payment.sacrifices.contains(&object)
        && engine
            .effective_activated_ability_definition(activation.source, activation.ability_ordinal)
            .and_then(|ability| ability.activation.as_ref())
            .is_some_and(|activation| activation.source_disposition.leaves_battlefield())
}

impl Driver {
    pub(super) fn choose_payment_sacrifices(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        payment: &PendingManaPaymentDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        let source = self.object(engine, &action.source)?;
        let matches_source = match payment.subject {
            vizier_magic::PaymentSubject::Spell(object) => object == source,
            // A case names a resolving ability by its source, as it does for
            // an object choice.
            vizier_magic::PaymentSubject::ResolutionAbility(object) => {
                object == source
                    || engine.state().objects().get(object).is_some_and(|stack| {
                        matches!(&stack.role,
                            vizier_magic::state::ObjectRole::StackAbility(ability)
                                if ability.source
                                    == vizier_magic::state::ObjectReference::Live(source))
                    })
            }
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
        let value = action.value.as_ref().and_then(|value| value.kind.as_ref());
        // A cast whose target another player chose has no `choosing` left.
        if value == Some(&proto::value::Kind::Boolean(true)) {
            return self.elect_optional_cost(engine, actor, payment);
        }
        let Some(proto::value::Kind::List(list)) = value else {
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
        if objects
            .iter()
            .enumerate()
            .any(|(index, object)| objects[..index].contains(object))
            || !offered_in_order(engine, payment, &objects)
        {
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

    fn elect_optional_cost(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        payment: &PendingManaPaymentDecision,
    ) -> Result<ActionStatus, ComplianceError> {
        let command_id = engine
            .pending_command_id()
            .ok_or_else(|| ComplianceError::fault("payment lost its suspended command"))?;
        let outcome = self.submit(
            engine,
            Self::meta(engine, actor, command_id),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: super::execute_cast_kicker::election(payment),
            },
        )?;
        match outcome {
            MagicOutcome::SuspendedPayment(_) => Ok(ActionStatus::Suspended),
            other => super::outcome_status(&other),
        }
    }

    /// A case that pays by hand names the chosen objects with `choosing` on
    /// the announcement, as one that pays automatically does. They go with
    /// the payment that the case commits, which the engine checks.
    pub(super) fn keep_named_sacrifices(
        &mut self,
        engine: &MagicEngine,
        payment: &vizier_magic::PendingManaPaymentDecision,
        choices: Option<&proto::ChoiceSet>,
    ) -> Result<(), ComplianceError> {
        let aliases = choices
            .and_then(|choices| choices.payment.as_ref())
            .map_or(&[][..], |payment| payment.sacrifices.as_slice());
        if aliases.is_empty() {
            return Ok(());
        }
        let mut selection = vizier_magic::PaymentSelection::default();
        for alias in aliases {
            let object = self.object(engine, alias)?;
            if !implicit_source_sacrifice(engine, payment, object) {
                selection.sacrifices.push(object);
            }
        }
        self.staged_payment = Some((payment.id, selection));
        Ok(())
    }
}

#[cfg(test)]
mod resolution_tests {
    #[test]
    fn ward_checks_the_explicit_sacrifice_before_attempting_automatic_payment() {
        let source = include_str!(
            "../../../compliance/cases/sets/BRO/mishra-tamer-ward-wrong-controller.mtg"
        );
        let paid = source.replace("[$theirs];", "[$fodder]; B payment auto;");
        let cancelled = source.replace(
            "B choose for $mishra choice 0 = [$theirs];",
            "B payment cancel;",
        );
        let oracle =
            include_str!("../../vizier-magic/tests/printed_recipient_roots/mak_fawa_sources.jsonl")
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect::<Vec<_>>();
        let inputs = [source.as_bytes(), paid.as_bytes(), cancelled.as_bytes()];
        let mut run =
            crate::adapter::fixture_session_for_sources_with_oracle(&inputs, &oracle).unwrap();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let invalid = run(source.as_bytes(), "ward-invalid", path);
            let message = String::from_utf8(invalid.output).unwrap();
            assert_eq!(invalid.code, 1, "{path:?}: {message}");
            assert!(
                message.contains("chosen object cannot pay the additional cost"),
                "{message}"
            );
            for (script, zone) in [(&paid, "B.graveyard"), (&cancelled, "battlefield")] {
                let result = run(script.as_bytes(), "ward-response", path);
                let text = String::from_utf8(result.output).unwrap();
                assert_eq!(result.code, 0, "{path:?}: {text}");
                assert!(text.contains(&format!("$fodder.zone = {zone};")), "{text}");
                assert!(text.contains("$theirs.zone = battlefield;"), "{text}");
            }
        }
    }
}

#[cfg(test)]
mod cycled_source_tests {
    #[test]
    fn named_discard_of_a_cycled_source_remains_implicit() {
        let source =
            include_str!("../../../compliance/cases/sets/DFT/valor-s-flagship-pilot-copy.mtg");
        assert!(source.contains("discard = $card;"));
        let oracle = include_str!("testdata/cycled-source.jsonl")
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect::<Vec<_>>();
        let mut run =
            crate::adapter::fixture_session_for_sources_with_oracle(&[source.as_bytes()], &oracle)
                .unwrap();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = run(source.as_bytes(), "cycled-source", path);
            let output = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, 0, "{path:?}: {output}");
        }
    }
}
