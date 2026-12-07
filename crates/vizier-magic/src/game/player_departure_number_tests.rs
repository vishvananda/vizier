use super::*;

#[test]
fn departed_number_chooser_is_replaced_without_changing_effect_controller() {
    replace_number_chooser(false);
}

#[test]
fn departed_child_number_chooser_is_replaced_without_changing_effect_controller() {
    replace_number_chooser(true);
}

fn replace_number_chooser(child: bool) {
    let (mut prepared, mut first_command) = engine_in_context_with_players(
        &[SHAPESHIFTER, "fc04f621-338b-4d4c-bf57-5e5a00d990f0"],
        child,
        &[PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)],
    );
    let order = crate::game::mulligan::players(&prepared.state);
    let owner = order[0];
    let departed = order[1];
    let source = permanent(&mut prepared, owner, owner, SHAPESHIFTER);
    control(&mut prepared, source, source, owner, departed);
    return_unused_hands(&mut prepared);
    turn::upkeep_fixture(&mut prepared, &mut first_command);
    for _ in 0..3 {
        let player = prepared.priority_holder().unwrap();
        pass(&mut prepared, player, &mut first_command);
    }
    // The upkeep prefix was replayed by finish_turn. Begin this
    // matrix's checkpoint history at the stable resolution boundary;
    // every interrupted command and retry below stays in that history.
    reset(&mut prepared);
    let origin = meta(
        &prepared,
        prepared.priority_holder().unwrap(),
        first_command,
    );
    first_command += 1;
    let MagicOutcome::SuspendedVariables(original) =
        prepared.submit(origin, MagicCommand::PassPriority)
    else {
        panic!("original number choice");
    };
    assert_eq!(original.player, departed);
    let stale = original
        .choose(crate::state::VariableId(0), 5.into())
        .unwrap();
    let checkpoint = prepared.serialization_record();
    restored_concession(&mut prepared, departed, first_command);
    payments::yielded_concession(&prepared, checkpoint, departed, first_command);
    assert_eq!(prepared.controller(source), Some(owner));
    assert_eq!(
        prepared
            .rules_query()
            .resolution_ability(original.spell)
            .unwrap()
            .controller,
        departed
    );
    let selection = prepared
        .pending_target_decision()
        .expect("replacement selector");
    assert_eq!(selection.player, order[2]);
    assert_eq!(selection.groups[0].legal_targets.len(), 3);
    let before = prepared.serialization_record();
    assert!(matches!(
        prepared.submit(meta(&prepared, departed, origin.command_id.0), stale),
        MagicOutcome::Rejected(_)
    ));
    assert!(
        prepared.serialization_record() == before,
        "stale answer changed checkpoint"
    );
    for second_departure in [None, Some(false), Some(true)] {
        for decline in [false, true] {
            // All variants share the verified first departure. Clone at the
            // first differing command, retaining its replay/idempotency history.
            let mut engine = prepared.clone();
            let mut command = first_command;
            let choice = match second_departure {
                None => select_number_player(
                    &mut engine,
                    if decline { order[2] } else { order[3] },
                    command,
                ),
                Some(false) => {
                    command += 1;
                    restored_concession(&mut engine, order[2], command);
                    assert_eq!(engine.pending_target_decision().unwrap().player, order[3]);
                    select_number_player(&mut engine, owner, command)
                }
                Some(true) => {
                    select_number_player(&mut engine, order[3], command);
                    command += 1;
                    restored_concession(&mut engine, order[3], command);
                    assert_eq!(engine.pending_target_decision().unwrap().player, order[2]);
                    select_number_player(&mut engine, owner, command)
                }
            };
            assert_eq!(choice.variables, original.variables);
            assert_eq!(engine.priority_holder(), None);
            turn::restore(&mut engine);
            let answer = if decline {
                MagicCommand::DecisionCancellation {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                }
            } else {
                choice
                    .choose(crate::state::VariableId(0), 5.into())
                    .unwrap()
            };
            let answer_meta = meta(&engine, choice.player, command);
            let outcome = engine.submit(answer_meta, answer.clone());
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            assert_eq!(engine.submit(answer_meta, answer), outcome);
            assert!(engine.in_flight.is_none());
            assert!(engine.active_flow().stack.resolving.is_none());
            let effective = engine.current_characteristics(source).unwrap();
            assert_eq!(effective.power.unwrap().get(), if decline { 0 } else { 5 });
            assert_eq!(
                effective.toughness.unwrap().get(),
                if decline { 7 } else { 2 }
            );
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
}

fn select_number_player(
    engine: &mut MagicEngine,
    selected: PlayerId,
    command: u64,
) -> crate::PendingVariableDecision {
    turn::restore(engine);
    let selection = engine
        .pending_target_decision()
        .expect("replacement selector");
    let answer = selection.choose_single(Target::Player(selected)).unwrap();
    let other = engine
        .participating_players()
        .into_iter()
        .find(|player| *player != selection.player)
        .unwrap();
    let before = engine.serialization_record();
    assert!(matches!(
        engine.submit(meta(engine, other, command), answer.clone()),
        MagicOutcome::Rejected(_)
    ));
    assert!(
        engine.serialization_record() == before,
        "unauthorized selector changed checkpoint"
    );
    let selection_meta = meta(engine, selection.player, command);
    let outcome = engine.submit(selection_meta, answer.clone());
    let MagicOutcome::SuspendedVariables(choice) = &outcome else {
        panic!("number answerer: {outcome:?}");
    };
    assert_eq!(choice.player, selected);
    assert_eq!(engine.submit(selection_meta, answer), outcome);
    turn::restore(engine);
    choice.clone()
}

#[test]
fn surviving_number_choice_can_be_answered_after_departure() {
    number_choice(false);
}

#[test]
fn surviving_child_number_choice_can_be_answered_after_departure() {
    number_choice(true);
}

fn number_choice(child: bool) {
    let (mut prepared, mut first_command) = engine_in_context(
        &[SHAPESHIFTER, "fc04f621-338b-4d4c-bf57-5e5a00d990f0"],
        child,
    );
    let order = crate::game::mulligan::players(&prepared.state);
    let chooser = order[1];
    let source = permanent(&mut prepared, order[2], chooser, SHAPESHIFTER);
    return_unused_hands(&mut prepared);
    turn::upkeep_fixture(&mut prepared, &mut first_command);
    for _ in 0..2 {
        let player = prepared.priority_holder().unwrap();
        pass(&mut prepared, player, &mut first_command);
    }
    reset(&mut prepared);
    for source_leaves in [false, true] {
        for decline in [false, true] {
            let mut engine = prepared.clone();
            let mut command = first_command;
            let leaver = if source_leaves { order[2] } else { order[0] };
            let origin = meta(&engine, engine.priority_holder().unwrap(), command);
            command += 1;
            let original = engine.submit(origin, MagicCommand::PassPriority);
            let MagicOutcome::SuspendedVariables(choice) = original else {
                panic!("number choice: {original:?}");
            };
            assert_eq!(choice.player, chooser);
            let stale = choice
                .choose(crate::state::VariableId(0), 5.into())
                .unwrap();
            let checkpoint = engine.serialization_record();
            restored_concession(&mut engine, leaver, command);
            payments::yielded_concession(&engine, checkpoint, leaver, command);
            assert_eq!(engine.priority_holder(), None);
            let renewed = engine
                .pending_variable_decision()
                .expect("surviving number choice");
            assert_eq!(renewed.player, chooser);
            assert_eq!(renewed.spell, choice.spell);
            assert_eq!(renewed.variables, choice.variables);
            assert_ne!(renewed.id, choice.id);
            assert!(engine.project(chooser).variable.is_some());
            let before = engine.serialization_record();
            assert!(matches!(
                engine.submit(meta(&engine, chooser, origin.command_id.0), stale),
                MagicOutcome::Rejected(_)
            ));
            assert!(
                engine.serialization_record() == before,
                "stale answer changed checkpoint"
            );
            turn::restore(&mut engine);
            let answer = if decline {
                MagicCommand::DecisionCancellation {
                    decision_id: renewed.id,
                    decision_revision: renewed.expected_revision,
                }
            } else {
                renewed
                    .choose(crate::state::VariableId(0), 5.into())
                    .unwrap()
            };
            let answer_meta = meta(&engine, chooser, command);
            let outcome = engine.submit(answer_meta, answer.clone());
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "source_leaves={source_leaves}, decline={decline}: {outcome:?}"
            );
            committed(&outcome);
            assert_eq!(engine.submit(answer_meta, answer), outcome);
            assert!(engine.in_flight.is_none());
            assert!(engine.stack_objects().is_empty());
            assert!(engine.active_flow().stack.resolving.is_none());
            if source_leaves {
                assert!(engine.state.active_object(source).is_none());
            } else {
                let effective = engine.current_characteristics(source).unwrap();
                assert_eq!(effective.power.unwrap().get(), if decline { 0 } else { 5 });
                assert_eq!(
                    effective.toughness.unwrap().get(),
                    if decline { 7 } else { 2 }
                );
            }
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
}
