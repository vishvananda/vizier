use super::*;

#[test]
fn cancelling_variable_payment_applies_the_unpaid_effect_without_tapping_sources() {
    for select_source in [false, true] {
        let (mut engine, mut driver, sources) = power_leak_engine();
        driver.finish_turn(&mut engine);
        let holder = engine.priority_holder().unwrap();
        driver.commit(&mut engine, holder, MagicCommand::PassPriority);
        let holder = engine.priority_holder().unwrap();
        let outcome = driver.submit(
            &mut engine,
            holder,
            MagicCommand::PassPriority,
            "resolve variable payment".to_owned(),
        );
        let MagicOutcome::SuspendedVariables(variables) = outcome else {
            panic!("variable choice: {outcome:?}");
        };
        let meta = driver.meta(&engine, PlayerId(2));
        let outcome = engine.submit(meta, variables.choose_x(2.into()).unwrap());
        let MagicOutcome::SuspendedPayment(mut payment) = outcome else {
            panic!("payment: {outcome:?}");
        };
        if select_source {
            let activation = payment.sources[0];
            payment = crate::game::test_support::stage(
                &mut engine,
                &crate::game::PaymentPart::Source(activation),
            );
        }
        let mut restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .unwrap();
        restored.set_execution_mode(crate::ExecutionMode::Production);
        let cancel = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Cancel,
        };
        let outcome = engine.submit(meta, cancel.clone());
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert_eq!(restored.submit(meta, cancel.clone()), outcome);
        assert_eq!(engine.player(PlayerId(2)).unwrap().life, 18.into());
        assert!(sources.iter().all(
            |source| matches!(&engine.state.active_object(*source).unwrap().role,
                ObjectRole::Permanent(permanent) if !permanent.tapped)
        ));
        assert!(engine.stack_objects().is_empty());
        assert_eq!(
            engine.serialization_record(),
            restored.serialization_record()
        );
        let after = engine.serialization_record();
        assert_eq!(engine.submit(meta, cancel), outcome);
        assert_eq!(engine.serialization_record(), after);
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .unwrap(),
            engine.state
        );
    }
}
