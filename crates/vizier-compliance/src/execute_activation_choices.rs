use super::{
    ActionStatus, ClientCommandId, ComplianceError, Driver, MagicCommand, MagicEngine,
    MagicOutcome, ManaPaymentChoice, PlayerId, proto,
};

pub(super) enum ActivationChoiceProgress {
    Outcome(MagicOutcome),
    Status(ActionStatus),
}

impl Driver {
    pub(super) fn resolve_activation_choices(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::ActivateAction,
        next: Option<&proto::action::Kind>,
        command_id: ClientCommandId,
        mut outcome: MagicOutcome,
    ) -> Result<ActivationChoiceProgress, ComplianceError> {
        if let MagicOutcome::SuspendedTextWord(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "activation suspended for a text-word choice with no following choice action",
                ));
            }
            self.pending_text_word = Some(choice);
            return Ok(ActivationChoiceProgress::Status(ActionStatus::Suspended));
        }
        if let MagicOutcome::SuspendedValueChoice(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "activation suspended for a value choice with no following choice action",
                ));
            }
            self.pending_value = Some(choice);
            return Ok(ActivationChoiceProgress::Status(ActionStatus::Suspended));
        }
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            if matches!(next, Some(proto::action::Kind::ChoosePayment(_))) {
                self.pending_payment = Some(payment);
                self.settle_after_payment = !action.hold;
                return Ok(ActivationChoiceProgress::Status(ActionStatus::Suspended));
            }
            let mut sacrifices = Vec::new();
            for alias in action
                .choices
                .as_ref()
                .and_then(|choices| choices.payment.as_ref())
                .map_or(&[][..], |payment| payment.sacrifices.as_slice())
            {
                let object = self.object(engine, alias)?;
                // Sacrificing the ability's own source is part of its cost,
                // not a choice the payment offers: naming it asks for what
                // the rules already take.
                if matches!(
                    payment.subject,
                    vizier_magic::PaymentSubject::ActivatedAbility(activation)
                        if activation.source == object
                ) && !payment.sacrifices.contains(&object)
                {
                    continue;
                }
                if !payment.sacrifices.contains(&object) {
                    return Ok(ActivationChoiceProgress::Status(ActionStatus::Rejected(
                        "chosen object cannot pay the additional cost".to_owned(),
                    )));
                }
                sacrifices.push(object);
            }
            outcome = self.submit(
                engine,
                Self::meta(engine, actor, command_id),
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::AutoPay { sacrifices },
                },
            )?;
            // Paying may trigger an ability whose modes are chosen as it is
            // put on the stack.
            if let MagicOutcome::SuspendedModes(choice) = outcome {
                if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                    return Err(ComplianceError::invalid(
                        "activation suspended for a mode choice with no following choice action",
                    ));
                }
                self.pending_modes = Some(choice);
                return Ok(ActivationChoiceProgress::Status(ActionStatus::Suspended));
            }
        }
        if let MagicOutcome::SuspendedObjectChoice(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "ability action suspended for an object choice with no following choice action",
                ));
            }
            self.pending_object_choice = Some(choice);
            return Ok(ActivationChoiceProgress::Status(ActionStatus::Suspended));
        }
        Ok(ActivationChoiceProgress::Outcome(outcome))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn manual_activation_payment_preserves_only_an_explicit_hold() {
        let template = r#"compliance = 3;
id = "foundation.mana.manual_activation_hold";
case = "Manual payment and priority retention are independent";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {
  card @subject { name = "Generic Waterbend Base Stats"; types = [creature]; power = 2; toughness = 5; oracle_text = "Waterbend {3}: This creature has base power and toughness 5/2 until end of turn."; }
  card @helper { name = "Generic Payment Helper"; types = [artifact]; }
}
state {
  card @subject as $subject { owner = A; controller = A; zone = battlefield; }
  card @helper as $one { owner = A; controller = A; zone = battlefield; }
  card @helper as $two { owner = A; controller = A; zone = battlefield; }
  card @helper as $three { owner = A; controller = A; zone = battlefield; }
}
actions {
  A activate $subject ability printed 1 HOLD;
  A payment activate $one;
  A payment activate $two;
  A payment activate $three;
  A payment commit;
}
"#;
        let sources = [
            template.replace("HOLD", "hold"),
            template.replace(" HOLD", ""),
        ];
        let slices = sources.iter().map(String::as_bytes).collect::<Vec<_>>();
        let mut execute = crate::adapter::fixture_session_for_sources(&slices).unwrap();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            for (source, held) in sources.iter().zip([true, false]) {
                let result = execute(source.as_bytes(), "manual-activation-hold", path);
                let output = String::from_utf8(result.output).unwrap();
                assert_eq!(result.code, 0, "{path:?}: {output}");
                let (power, toughness) = if held { (2, 5) } else { (5, 2) };
                assert!(
                    output.contains(&format!("$subject.power = {power};")),
                    "{output}"
                );
                assert!(
                    output.contains(&format!("$subject.toughness = {toughness};")),
                    "{output}"
                );
                assert_eq!(output.contains("stack.objects = [];"), !held, "{output}");
                for alias in ["one", "two", "three"] {
                    assert!(
                        output.contains(&format!("${alias}.tapped = true;")),
                        "{output}"
                    );
                }
            }
        }
    }
}
