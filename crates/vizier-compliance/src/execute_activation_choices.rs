use super::payment_sacrifices::{implicit_source_sacrifice, offered_in_order};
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
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            if matches!(next, Some(proto::action::Kind::ChoosePayment(_))) {
                self.keep_named_sacrifices(engine, &payment, action.choices.as_ref())?;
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
                if implicit_source_sacrifice(engine, &payment, object) {
                    continue;
                }
                sacrifices.push(object);
            }
            if !offered_in_order(engine, &payment, &sacrifices) {
                return Ok(ActivationChoiceProgress::Status(ActionStatus::Rejected(
                    "chosen object cannot pay the additional cost".to_owned(),
                )));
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
    #[test]
    fn explicit_self_choice_does_not_substitute_another_creature() {
        let refused = include_str!(
            "../../../compliance/cases/sets/MID/lord-of-the-forsaken-mill-self-refused.mtg"
        );
        let accepted = refused.replace("sacrifice = $lord;", "sacrifice = $second;");
        let refused_manual = refused.replace(
            "sacrifice = $lord; };",
            "sacrifice = $lord; }; A payment auto;",
        );
        let accepted_manual = accepted.replace(
            "sacrifice = $second; };",
            "sacrifice = $second; }; A payment auto;",
        );
        let bytes = [
            refused.as_bytes(),
            accepted.as_bytes(),
            refused_manual.as_bytes(),
            accepted_manual.as_bytes(),
        ];
        let oracle = include_str!(
            "../../vizier-magic/tests/printed_recipient_roots/lord-mill-sources.jsonl"
        )
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
        let mut run =
            crate::adapter::fixture_session_for_sources_with_oracle(&bytes, &oracle).unwrap();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            for (bad, good) in [
                (refused, accepted.as_str()),
                (refused_manual.as_str(), accepted_manual.as_str()),
            ] {
                let bad = run(bad.as_bytes(), "lord-self-sacrifice", path);
                assert_eq!(bad.code, 1, "{path:?}: {:?}", bad.output);
                let good = run(good.as_bytes(), "lord-other-sacrifice", path);
                let output = String::from_utf8(good.output).unwrap();
                assert_eq!(good.code, 0, "{path:?}: {output}");
                assert!(output.contains("$first.zone = A.graveyard;"), "{output}");
                assert!(output.contains("$second.zone = A.graveyard;"), "{output}");
                assert!(output.contains("$lord.zone = battlefield;"), "{output}");
            }
        }
    }

    #[test]
    fn named_source_sacrifice_remains_implicit_for_a_real_source_cost() {
        let source = include_str!("testdata/activated-shrink-stack-source.mtg");
        let original = "A activate $large_shrink ability printed 2 targeting $second_target hold creating $shrink;";
        let named = "A activate $large_shrink ability printed 2 targeting $second_target hold choosing { sacrifice = $large_shrink; };";
        assert!(source.contains(original));
        let automatic = source.replace(original, named);
        // This activation finishes its cost at target selection. Compare
        // explicit naming with the same cost paid implicitly. The Lord
        // fixture above covers both payment paths when a choice remains.
        let implicit = source.replace(
            original,
            "A activate $large_shrink ability printed 2 targeting $second_target hold;",
        );
        let mut run = crate::adapter::fixture_session_for_sources(&[
            automatic.as_bytes(),
            implicit.as_bytes(),
        ])
        .unwrap();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            for fixture in [&automatic, &implicit] {
                let result = run(fixture.as_bytes(), "implicit-source-sacrifice", path);
                let output = String::from_utf8(result.output).unwrap();
                assert_eq!(result.code, 0, "{path:?}: {output}");
                assert!(
                    output.contains("$large_shrink.zone = A.graveyard;"),
                    "{output}"
                );
            }
        }
    }
}
