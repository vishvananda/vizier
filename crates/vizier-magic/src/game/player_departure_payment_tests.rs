use super::*;

#[path = "player_departure_surviving_payment_tests.rs"]
mod surviving;

#[path = "player_departure_counter_payment_tests.rs"]
mod counters;

#[test]
fn a_departed_payer_does_not_receive_a_resolution_payment_choice() {
    departed_payer(false, false);
}

#[test]
fn a_departed_child_payer_does_not_receive_a_resolution_payment_choice() {
    departed_payer(true, false);
}

#[test]
fn concession_finishes_an_open_resolution_payment_without_reopening_priority() {
    departed_payer(false, true);
}

#[test]
fn child_concession_finishes_an_open_resolution_payment_without_reopening_priority() {
    departed_payer(true, true);
}

#[test]
fn concession_preserves_committed_resolution_payment_preparation() {
    departed_resource_payer(false, None);
}

#[test]
fn child_concession_preserves_committed_resolution_payment_preparation() {
    departed_resource_payer(true, None);
}

#[test]
fn life_payment_survives_the_prepared_ability_controllers_departure() {
    for paid in [false, true] {
        departed_resource_payer(false, Some(paid));
    }
}

#[test]
fn child_life_payment_survives_the_prepared_ability_controllers_departure() {
    for paid in [false, true] {
        departed_resource_payer(true, Some(paid));
    }
}

fn departed_resource_payer(child: bool, surviving_payment: Option<bool>) {
    let (mut engine, mut command) = engine_in_context(
        &[BEARS, BRONZE_TABLET, "fc04f621-338b-4d4c-bf57-5e5a00d990f0"],
        child,
    );
    let order = crate::game::mulligan::players(&engine.state);
    let controller = order[0];
    let payer = order[1];
    let source = permanent(&mut engine, controller, controller, BRONZE_TABLET);
    let target = permanent(&mut engine, payer, controller, BEARS);
    engine
        .state
        .instances
        .get_mut(engine.state.active_game_id())
        .unwrap()
        .players
        .get_mut(&controller)
        .unwrap()
        .unlimited_mana = true;
    reset(&mut engine);
    while engine.priority_holder() != Some(controller) {
        let holder = engine.priority_holder().unwrap();
        pass(&mut engine, holder, &mut command);
    }
    let activation_meta = meta(&engine, controller, command);
    command += 1;
    let activation = engine.submit(
        activation_meta,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 2,
            },
        },
    );
    let MagicOutcome::Suspended(targets) = activation else {
        panic!("Tablet target choice: {activation:?}");
    };
    committed(&engine.submit(
        activation_meta,
        targets.choose_single(Target::Object(target)).unwrap(),
    ));
    for _ in 0..2 {
        let holder = engine.priority_holder().unwrap();
        pass(&mut engine, holder, &mut command);
    }
    let holder = engine.priority_holder().unwrap();
    let origin = meta(&engine, holder, command);
    command += 1;
    let preparation = engine.submit(origin, MagicCommand::PassPriority);
    committed(&preparation);
    let choice = engine
        .pending_object_choice_decision()
        .expect("post-preparation life payment");
    assert_eq!(choice.player, payer);
    let stale_meta = meta(&engine, payer, origin.command_id.0);
    let stale = choice.cancel();
    let source = object_in(&engine, None, ZoneKind::Exile, BRONZE_TABLET);
    let target = object_in(&engine, None, ZoneKind::Exile, BEARS);
    let stack_object = engine.stack_objects()[0];
    assert_eq!(
        engine.active_flow().stack.live_resolving(),
        Some(stack_object)
    );
    let checkpoint = engine.serialization_record();
    let batches = engine.batches.len();
    let leaver = if surviving_payment.is_some() {
        controller
    } else {
        payer
    };
    restored_concession(&mut engine, leaver, command);
    assert_eq!(engine.batches.len(), batches + 1);
    yielded_concession(&engine, checkpoint, leaver, command);
    assert_eq!(
        engine.submit(origin, MagicCommand::PassPriority),
        preparation
    );
    let before = engine.state.clone();
    assert!(matches!(
        engine.submit(stale_meta, stale),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(engine.state, before);
    if let Some(paid) = surviving_payment {
        let refreshed = engine
            .pending_resolution_payment_decision()
            .expect("surviving life payer");
        assert_eq!(refreshed.player, payer);
        assert_eq!(refreshed.source, stack_object);
        assert_ne!(refreshed.id, choice.id);
        assert_eq!(refreshed.candidates, [stack_object]);
        let visible = engine
            .project(payer)
            .object_choice
            .expect("visible payment");
        assert_eq!(visible.prompt, "Pay 10 life?");
        assert!(visible.cancelable);
        assert_eq!(visible.candidates.len(), 1);
        assert!(engine.project(order[2]).object_choice.is_none());
        assert!(engine.state.active_object(source).is_none());
        assert!(engine.state.active_object(stack_object).is_none());
        assert_eq!(engine.priority_holder(), None);
        turn::restore(&mut engine);
        let answer = if paid {
            refreshed.choose(stack_object).unwrap()
        } else {
            refreshed.cancel()
        };
        let answer_meta = meta(&engine, payer, command);
        let outcome = engine.submit(answer_meta, answer.clone());
        committed(&outcome);
        assert_eq!(engine.submit(answer_meta, answer), outcome);
        assert!(engine.in_flight.is_none());
        assert!(engine.active_flow().stack.resolving.is_none());
        assert!(engine.stack_objects().is_empty());
        assert_eq!(object_in(&engine, None, ZoneKind::Exile, BEARS), target);
        // This is two ownership instructions, not an all-or-nothing exchange.
        assert_eq!(
            engine.object_owner(target),
            Some(if paid { payer } else { controller })
        );
        assert_eq!(
            engine.player(payer).unwrap().life,
            (if paid { 10 } else { 20 }).into()
        );
        assert_eq!(
            engine.submit(origin, MagicCommand::PassPriority),
            preparation
        );
        assert_eq!(
            engine.state.active_game_id() != engine.state.root_game,
            child
        );
        turn::restore(&mut engine);
        return;
    }
    assert!(engine.in_flight.is_none());
    assert!(engine.stack_objects().is_empty());
    assert!(engine.state.active_object(target).is_none());
    // The source was already exiled. The unpaid branch may update its owner,
    // but must not repeat preparation by creating another source incarnation.
    assert_eq!(
        object_in(&engine, None, ZoneKind::Exile, BRONZE_TABLET),
        source
    );
    assert_eq!(engine.player(payer).unwrap().life, 20.into());
    assert_eq!(
        engine.state.active_game_id() != engine.state.root_game,
        child
    );
    turn::restore(&mut engine);
}

fn departed_payer(child: bool, during_choice: bool) {
    let mut total_yields = 0;
    for (oracle, lock_amount) in [(PARALYZE, false), (POWER_LEAK, false), (POWER_LEAK, true)] {
        if lock_amount && !during_choice {
            continue;
        }
        let (mut engine, mut command) = engine_in_context(
            &[
                BEARS,
                AURA,
                oracle,
                FOREST,
                "fc04f621-338b-4d4c-bf57-5e5a00d990f0",
            ],
            child,
        );
        let order = crate::game::mulligan::players(&engine.state);
        let payer = order[1];
        let owner = order[2];
        let creature = permanent(&mut engine, payer, payer, BEARS);
        let target = if oracle == POWER_LEAK {
            permanent_with_attachment(&mut engine, payer, payer, AURA, Some(creature))
        } else {
            creature
        };
        permanent_with_attachment(&mut engine, owner, owner, oracle, Some(target));
        if lock_amount {
            permanent(&mut engine, payer, payer, FOREST);
            engine
                .state
                .instances
                .get_mut(engine.state.active_game_id())
                .unwrap()
                .players
                .get_mut(&payer)
                .unwrap()
                .unlimited_mana = false;
            reset(&mut engine);
        }
        return_unused_hands(&mut engine);
        turn::upkeep_fixture(&mut engine, &mut command);
        assert_eq!(engine.active_player(), Some(payer));
        assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
        let trigger = engine.stack_objects()[0];
        let interrupted = if during_choice {
            for _ in 0..2 {
                let holder = engine.priority_holder().unwrap();
                pass(&mut engine, holder, &mut command);
            }
            let holder = engine.priority_holder().unwrap();
            let origin = meta(&engine, holder, command);
            command += 1;
            let outcome = engine.submit(origin, MagicCommand::PassPriority);
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::SuspendedPayment(_) | MagicOutcome::SuspendedVariables(_)
                ),
                "{outcome:?}"
            );
            if lock_amount {
                lock_payment_amount(&mut engine, payer, origin.command_id.0, outcome);
            }
            let cursor = engine.in_flight.as_ref().unwrap();
            let answer_meta = meta(&engine, payer, origin.command_id.0);
            let answer = MagicCommand::DecisionCancellation {
                decision_id: cursor.decision,
                decision_revision: cursor.decision_revision,
            };
            Some((origin, answer_meta, answer))
        } else {
            None
        };
        let checkpoint = during_choice.then(|| engine.serialization_record());
        let parent_before = child.then(|| {
            engine
                .state
                .instances
                .get(engine.state.root_game)
                .unwrap()
                .clone()
        });
        let removed_components = departing_components(&engine, payer);
        let prior_batches = engine.batches.len();
        let prior_revision = engine.state.revision;
        restored_concession(&mut engine, payer, command);
        assert_eq!(engine.batches.len(), prior_batches + 1);
        assert_eq!(engine.state.revision.0, prior_revision.0 + 1);
        if let Some(checkpoint) = checkpoint {
            total_yields += yielded_concession(&engine, checkpoint, payer, command);
        }
        command += 1;
        if let Some((origin, answer_meta, answer)) = interrupted {
            assert_eq!(
                engine.submit(origin, MagicCommand::PassPriority),
                MagicOutcome::DecisionAborted
            );
            let before = engine.state.clone();
            assert!(matches!(
                engine.submit(answer_meta, answer),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(engine.state, before);
        } else {
            assert_eq!(engine.stack_objects(), vec![trigger]);
            for _ in 0..2 {
                let holder = engine.priority_holder().unwrap();
                pass(&mut engine, holder, &mut command);
            }
        }
        assert!(engine.in_flight.is_none());
        assert!(engine.stack_objects().is_empty());
        if let Some(mut parent) = parent_before {
            // Retired physical cards are parked outside the root game, not
            // lost with the child. Only that pool may change in the parent.
            let pool = &mut parent.players.get_mut(&payer).unwrap().outside_game;
            pool.extend(removed_components);
            pool.sort_unstable();
            let mut actual = engine
                .state
                .instances
                .get(engine.state.root_game)
                .unwrap()
                .clone();
            actual
                .players
                .get_mut(&payer)
                .unwrap()
                .outside_game
                .sort_unstable();
            assert_eq!(
                actual, parent,
                "parent gameplay remains frozen for {oracle}"
            );
        }
        for survivor in [order[0], owner] {
            assert_eq!(engine.player(survivor).unwrap().life, 20.into());
        }
        assert_eq!(
            engine.state.active_game_id() != engine.state.root_game,
            child
        );
        turn::restore(&mut engine);
    }
    if during_choice {
        assert!(total_yields > 0, "exercise a suspended payment conclusion");
    }
}

fn lock_payment_amount(
    engine: &mut MagicEngine,
    payer: PlayerId,
    command: u64,
    outcome: MagicOutcome,
) {
    let MagicOutcome::SuspendedVariables(choice) = outcome else {
        panic!("amount choice");
    };
    let outcome = engine.submit(
        meta(engine, payer, command),
        choice
            .choose(crate::state::VariableId(0), 1.into())
            .unwrap(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    assert_eq!(engine.validate_in_flight(), Ok(()));
    let cursor = engine.in_flight.as_ref().unwrap();
    let crate::game::in_flight::InFlightStage::Payment(choices) = &cursor.stage else {
        panic!("locked amount");
    };
    let mut invalid = choices.clone();
    invalid
        .variables
        .insert(crate::state::VariableId(0), (-1).into());
    assert!(
        engine
            .validate_in_flight_choices(cursor.subject, cursor.meta.player, &invalid)
            .is_err()
    );
    invalid.variables = std::collections::BTreeMap::from([(crate::state::VariableId(1), 1.into())]);
    assert!(
        engine
            .validate_in_flight_choices(cursor.subject, cursor.meta.player, &invalid)
            .is_err()
    );
}

pub(super) fn yielded_concession(
    expected: &MagicEngine,
    checkpoint: crate::MagicEngineRecord,
    leaver: PlayerId,
    command: u64,
) -> usize {
    let mut engine =
        MagicEngine::from_serialization_record(expected.pack.clone(), checkpoint).unwrap();
    let before = engine.state.clone();
    let batches = engine.batches.len();
    engine.set_execution_mode(ExecutionMode::Production);
    engine.set_work_budget(1).unwrap();
    let mut outcome = engine
        .submit_tracked(meta(&engine, leaver, command), MagicCommand::Concede)
        .outcome;
    let mut yields = 0;
    while matches!(outcome, MagicOutcome::WorkYield(_)) {
        yields += 1;
        assert!(yields < 20, "bounded payment conclusion");
        assert_eq!(engine.state, before);
        assert_eq!(engine.batches.len(), batches);
        turn::restore(&mut engine);
        outcome = engine.resume_work_tracked().unwrap().outcome;
    }
    committed(&outcome);
    assert_eq!(engine.state, expected.state);
    assert_eq!(engine.batches, expected.batches);
    assert_eq!(engine.idempotency, expected.idempotency);
    yields
}
