use super::*;

fn child() -> (MagicEngine, u64, Vec<PlayerId>) {
    let mut engine = engine();
    let mut command = 1;
    let shah = object_in(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Hand,
        "fc04f621-338b-4d4c-bf57-5e5a00d990f0",
    );
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: shah },
    );
    for player in [PlayerId(1), PlayerId(2), PlayerId(3)] {
        pass(&mut engine, player, &mut command);
    }
    assert_ne!(engine.state.active_game_id(), engine.state.root_game);
    let order = crate::game::mulligan::players(&engine.state);
    (engine, command, order)
}

#[test]
fn child_setup_redraws_after_last_decider_leaves_without_resuming_parent() {
    let (mut engine, mut command, order) = child();
    submit(&mut engine, order[0], &mut command, MagicCommand::Mulligan);
    submit(
        &mut engine,
        order[1],
        &mut command,
        MagicCommand::KeepOpeningHand,
    );
    let game = engine.state.active_game_id();
    restored_concession(&mut engine, order[2], command);
    command += 1;
    assert_eq!(engine.state.active_game_id(), game);
    assert_eq!(
        engine
            .player(order[0])
            .unwrap()
            .opening_hand
            .mulligans_taken,
        1
    );
    assert_eq!(crate::game::mulligan::next_player(&engine), Some(order[0]));
    submit(
        &mut engine,
        order[0],
        &mut command,
        MagicCommand::KeepOpeningHand,
    );
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    assert_eq!(engine.priority_holder(), Some(order[0]));
    turn::restore(&mut engine);
}

#[test]
fn child_setup_rebuilds_bottom_choice_after_starting_player_leaves() {
    let (mut engine, mut command, order) = child();
    for _ in 0..2 {
        for player in &order {
            submit(&mut engine, *player, &mut command, MagicCommand::Mulligan);
        }
    }
    assert_eq!(
        engine.pending_object_group_decision().unwrap().player,
        order[0]
    );
    restored_concession(&mut engine, order[0], command);
    command += 1;
    let parent = engine
        .state
        .instances
        .get(engine.state.root_game)
        .unwrap()
        .clone();
    assert_eq!(
        engine.pending_object_group_decision().unwrap().player,
        order[1]
    );
    for player in &order[1..] {
        let decision = engine.pending_object_group_decision().unwrap();
        assert_eq!(decision.player, *player);
        let cursor = engine.in_flight.as_ref().unwrap();
        let mut answer_meta = meta(&engine, *player, cursor.meta.command_id.0);
        answer_meta.base_revision = cursor.meta.base_revision;
        let outcome = engine.submit(
            answer_meta,
            MagicCommand::ChooseObjectGroup {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                objects: vec![decision.candidates[0]],
            },
        );
        committed(&outcome);
        turn::restore(&mut engine);
    }
    for player in &order[1..] {
        submit(
            &mut engine,
            *player,
            &mut command,
            MagicCommand::KeepOpeningHand,
        );
    }
    assert_eq!(engine.active_player(), Some(order[1]));
    assert_eq!(engine.active_flow().turn.ordinal, 1);
    assert_eq!(
        engine.state.instances.get(engine.state.root_game),
        Some(&parent)
    );
    turn::restore(&mut engine);
}
