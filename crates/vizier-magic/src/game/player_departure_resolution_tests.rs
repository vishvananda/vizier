use super::*;

#[path = "player_departure_resolution_choice_tests.rs"]
mod choices;

#[path = "player_departure_number_tests.rs"]
mod numbers;

#[test]
fn departed_controllers_resolution_finishes_after_its_stack_object_leaves() {
    interrupted_resolution(false);
}

#[test]
fn departed_child_controllers_resolution_finishes_after_its_stack_object_leaves() {
    interrupted_resolution(true);
}

fn interrupted_resolution(child: bool) {
    for oracle in [DEMONIC_HORDES, CYCLONE] {
        let (mut engine, mut command) = published_engine_in_context(
            &[oracle, BEARS, "fc04f621-338b-4d4c-bf57-5e5a00d990f0"],
            child,
            &[PlayerId(1), PlayerId(2), PlayerId(3)],
        );
        let order = crate::game::mulligan::players(&engine.state);
        let payer = order[1];
        let owner = order[2];
        let source = permanent(&mut engine, owner, owner, oracle);
        control(&mut engine, source, source, owner, payer);
        return_unused_hands(&mut engine);
        turn::upkeep_fixture(&mut engine, &mut command);
        assert_eq!(engine.active_player(), Some(payer));
        assert_eq!(engine.controller(source), Some(payer));
        let stack_object = engine.stack_objects()[0];
        for _ in 0..2 {
            let holder = engine.priority_holder().unwrap();
            pass(&mut engine, holder, &mut command);
        }
        let holder = engine.priority_holder().unwrap();
        let origin = meta(&engine, holder, command);
        command += 1;
        let original_outcome = engine.submit(origin, MagicCommand::PassPriority);
        assert!(matches!(
            original_outcome,
            MagicOutcome::SuspendedPayment(_) | MagicOutcome::Committed(_)
        ));
        let choice = engine
            .pending_payment()
            .expect("departing controller's payment");
        assert_eq!(choice.player, payer);
        assert_eq!(engine.validate_in_flight(), Ok(()));
        let cursor = engine.in_flight.as_ref().unwrap();
        let crate::game::in_flight::InFlightStage::Payment(choices) = &cursor.stage else {
            panic!("locked payment choices");
        };
        for value in [-1, 0, 2] {
            let mut invalid = choices.clone();
            invalid
                .variables
                .insert(crate::state::VariableId(0), value.into());
            assert_eq!(
                engine.validate_in_flight_choices(cursor.subject, cursor.meta.player, &invalid),
                Err(crate::EngineFault::InvalidInFlightChoices),
            );
        }
        let mut invalid = choices.clone();
        invalid
            .variables
            .insert(crate::state::VariableId(1), 1.into());
        assert_eq!(
            engine.validate_in_flight_choices(cursor.subject, cursor.meta.player, &invalid),
            Err(crate::EngineFault::InvalidInFlightChoices),
        );
        let stale_meta = meta(&engine, payer, origin.command_id.0);
        let stale = MagicCommand::DecisionCancellation {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
        };
        let checkpoint = engine.serialization_record();
        let prior_batches = engine.batches.len();
        restored_concession(&mut engine, payer, command);
        assert_eq!(engine.batches.len(), prior_batches + 1);
        payments::yielded_concession(&engine, checkpoint, payer, command);
        assert!(engine.state.active_object(stack_object).is_none());
        assert!(engine.stack_objects().is_empty());
        assert!(engine.in_flight.is_none());
        assert_eq!(engine.controller(source), Some(owner));
        let ObjectRole::Permanent(permanent) = &engine.state.active_object(source).unwrap().role
        else {
            panic!("survivor still controls the source permanent");
        };
        assert_eq!(permanent.tapped, oracle == DEMONIC_HORDES);
        if oracle == CYCLONE {
            assert_eq!(
                engine
                    .state
                    .active_object(source)
                    .unwrap()
                    .counters
                    .values()
                    .copied()
                    .collect::<Vec<_>>(),
                vec![1.into()],
            );
        }
        let expected_retry = if matches!(original_outcome, MagicOutcome::Committed(_)) {
            original_outcome
        } else {
            MagicOutcome::DecisionAborted
        };
        assert_eq!(
            engine.submit(origin, MagicCommand::PassPriority),
            expected_retry
        );
        let before = engine.state.clone();
        assert!(matches!(
            engine.submit(stale_meta, stale),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.state, before);
        for survivor in [order[0], owner] {
            assert_eq!(engine.player(survivor).unwrap().life, 20.into());
        }
        assert_eq!(
            engine.state.active_game_id() != engine.state.root_game,
            child
        );
        turn::restore(&mut engine);
    }
}
