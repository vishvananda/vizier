use super::*;

#[test]
fn active_player_effect_resolves_after_that_player_leaves() {
    active_player_effect(false);
}

#[test]
fn active_player_effect_in_child_does_not_use_the_parent_active_player() {
    active_player_effect(true);
}

fn active_player_effect(in_child: bool) {
    let mut players = [PlayerId(1), PlayerId(2), PlayerId(3)];
    let mut engine = engine_with_hand(
        &players,
        &[BEARS, SIRENS_CALL, "fc04f621-338b-4d4c-bf57-5e5a00d990f0"],
    );
    let mut command = 1;
    if in_child {
        start_child_with_hand(&mut engine, &mut command);
        let active = engine.active_player().unwrap();
        let position = players.iter().position(|player| *player == active).unwrap();
        players.rotate_left(position);
    }
    let [a, b, c] = players;
    let b_creature = permanent(&mut engine, b, b, BEARS);
    let c_creature = permanent(&mut engine, c, c, BEARS);
    pass(&mut engine, a, &mut command);
    let call = object_in(&engine, Some(b), ZoneKind::Hand, SIRENS_CALL);
    submit(
        &mut engine,
        b,
        &mut command,
        MagicCommand::CastSpell { object: call },
    );
    assert_eq!(engine.stack_objects().len(), 1);
    restored_concession(&mut engine, a, command);
    command += 1;
    assert_eq!(engine.active_player(), None);
    assert_eq!(engine.priority_holder(), Some(b));
    let parent = engine
        .state
        .instances
        .get(engine.state.root_game)
        .unwrap()
        .clone();
    pass(&mut engine, b, &mut command);
    turn::restore(&mut engine);
    pass(&mut engine, c, &mut command);
    turn::restore(&mut engine);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(b)))
            .len(),
        1,
    );
    assert_eq!(engine.state.active_effects().count(), 0);
    turn::finish_turn(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(b));
    assert!(engine.state.objects().get(b_creature).is_some());
    assert!(engine.state.objects().get(c_creature).is_some());
    if in_child {
        assert_eq!(
            engine.state.instances.get(engine.state.root_game),
            Some(&parent)
        );
    }
}

fn start_child_with_hand(engine: &mut MagicEngine, command: &mut u64) {
    let players = engine.participating_players();
    let cards = players
        .iter()
        .flat_map(|player| {
            [BEARS, SIRENS_CALL]
                .map(|oracle| object_in(engine, Some(*player), ZoneKind::Hand, oracle))
        })
        .collect::<Vec<_>>();
    let shah = object_in(
        engine,
        Some(PlayerId(1)),
        ZoneKind::Hand,
        "fc04f621-338b-4d4c-bf57-5e5a00d990f0",
    );
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object: shah },
    );
    for player in players {
        pass(engine, player, command);
    }
    assert_ne!(engine.state.active_game_id(), engine.state.root_game);
    while let Some(player) = crate::game::mulligan::next_player(engine) {
        submit(engine, player, command, MagicCommand::KeepOpeningHand);
    }
    // Arrange the same regression after ordinary subgame setup. Keep each
    // transferred card's physical identity and use the production zone reducer.
    for card in cards {
        crate::game::tests::instance_isolation::move_card(engine, card, ZoneKind::Hand);
    }
    for player in engine
        .state
        .instances
        .get_mut(engine.state.active_game_id())
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    reset(engine);
}
