use super::*;

const FOUNDRY: &str = "00000000-0000-4000-8000-000000000953";

#[test]
fn departure_recomputes_a_pending_counter_payment_range() {
    counter_payment(false);
}

#[test]
fn child_departure_recomputes_a_pending_counter_payment_range() {
    counter_payment(true);
}

fn counter_payment(child: bool) {
    let (mut prepared, mut first_command) =
        engine_in_context(&[FOUNDRY, "fc04f621-338b-4d4c-bf57-5e5a00d990f0"], child);
    let order = crate::game::mulligan::players(&prepared.state);
    let payer = order[1];
    let source = permanent(&mut prepared, order[0], payer, FOUNDRY);
    fixture(
        &mut prepared,
        vec![MagicEventKind::ObjectCounterChanged {
            object: source,
            kind: crate::game::command::PLUS_ONE_PLUS_ONE_COUNTER,
            before: 0.into(),
            after: 3.into(),
            by: None,
        }],
    );
    return_unused_hands(&mut prepared);
    turn::upkeep_fixture(&mut prepared, &mut first_command);
    assert_eq!(prepared.active_player(), Some(payer));
    for _ in 0..2 {
        let holder = prepared.priority_holder().unwrap();
        pass(&mut prepared, holder, &mut first_command);
    }
    let origin = meta(
        &prepared,
        prepared.priority_holder().unwrap(),
        first_command,
    );
    first_command += 1;
    let original = prepared.submit(origin, MagicCommand::PassPriority);
    let MagicOutcome::SuspendedVariables(choice) = original else {
        panic!("counter payment: {original:?}");
    };
    assert_eq!(choice.player, payer);
    assert_eq!(choice.variables[0].maximum, 3.into());
    let stale = choice
        .choose(crate::state::VariableId(1), 3.into())
        .unwrap();
    for (departing_seat, &leaver) in order.iter().enumerate().take(3) {
        let mut engine = prepared.clone();
        let command = first_command;
        let checkpoint = engine.serialization_record();
        restored_concession(&mut engine, leaver, command);
        yielded_concession(&engine, checkpoint, leaver, command);
        let before = engine.serialization_record();
        assert!(matches!(
            engine.submit(meta(&engine, payer, origin.command_id.0), stale.clone()),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.serialization_record(), before);
        let paid = if leaver == payer {
            assert!(engine.pending_variable_decision().is_none());
            0
        } else {
            let refreshed = engine.pending_variable_decision().expect("surviving payer");
            assert_eq!(refreshed.player, payer);
            assert_eq!(refreshed.spell, choice.spell);
            assert_ne!(refreshed.id, choice.id);
            let maximum = if departing_seat == 0 { 0 } else { 3 };
            assert_eq!(
                refreshed.variables,
                [crate::PendingVariable {
                    allowed_values: Vec::new(),
                    id: crate::state::VariableId(1),
                    minimum: 0.into(),
                    maximum: maximum.into(),
                }]
            );
            assert_eq!(engine.validate_in_flight(), Ok(()));
            assert!(engine.project(payer).variable.is_some());
            assert_eq!(engine.priority_holder(), None);
            turn::restore(&mut engine);
            let paid = if maximum == 0 { 0 } else { 2 };
            let answer = refreshed
                .choose(crate::state::VariableId(1), paid.into())
                .unwrap();
            let answer_meta = meta(&engine, payer, command);
            let outcome = engine.submit(answer_meta, answer.clone());
            committed(&outcome);
            assert_eq!(engine.submit(answer_meta, answer), outcome);
            paid
        };
        let tokens = engine
            .state
            .active_objects()
            .filter(|(_, object)| {
                object.representation.card_like().is_some_and(|card| {
                    matches!(card.substrate, crate::state::CardSubstrate::Token { .. })
                })
            })
            .count();
        assert_eq!(tokens, usize::try_from(paid).unwrap());
        if departing_seat == 2 {
            assert_eq!(
                engine.state.active_object(source).unwrap().counters
                    [&crate::game::command::PLUS_ONE_PLUS_ONE_COUNTER],
                1.into()
            );
        } else {
            assert!(engine.state.active_object(source).is_none());
        }
        assert!(engine.in_flight.is_none());
        assert!(engine.stack_objects().is_empty());
        assert!(engine.active_flow().stack.resolving.is_none());
        assert_eq!(
            engine.submit(origin, MagicCommand::PassPriority),
            MagicOutcome::DecisionAborted
        );
        assert_eq!(
            engine.state.active_game_id() != engine.state.root_game,
            child
        );
        turn::restore(&mut engine);
    }
}
