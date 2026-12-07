use super::evaluator::RuntimeQueries;
use super::test_support::{BEARS, CARDS, declare_attack, move_to_zone, setup_battlefield};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

#[test]
fn concurrent_raid_triggers_survive_source_reentry_independently() {
    const SOURCE: &str = "00000000-0000-4000-8000-000000003912";
    super::hellbent_tests::empty_hand_death_trigger_survives_source_departure_and_rechecks_controller();
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000003912","name":"Generic Raid Flash Source","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Flash\nRaid — When this creature enters, if you attacked this turn, draw a card.","keywords":["Flash","Raid"],"power":"2","toughness":"3"}"#
    );
    let (mut engine, _, mut driver, sources, _) =
        setup_battlefield(MatchId(*b"raid-reentry-001"), &cards, &[SOURCE], &[]);
    let player = PlayerId(1);
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&player)
        .expect("player")
        .turn_usage
        .attacks_declared = 1_i64.into();
    let library = engine.location(ZoneKind::Library, Some(player));
    // Give both independent draws a card without exhausting the fixture library.
    let forest = engine
        .pack
        .id_for_oracle(super::test_support::FOREST)
        .expect("forest");
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let lands = engine
        .objects_in(battlefield)
        .iter()
        .copied()
        .filter(|object| {
            engine.owner(*object) == Some(player) && engine.card_definition(*object) == Some(forest)
        })
        .collect::<Vec<_>>();
    for (index, land) in lands.into_iter().enumerate() {
        move_to_zone(
            &mut engine,
            land,
            ZoneKind::Library,
            Some(player),
            ObjectRole::ZoneCard,
            89 + u64::try_from(index).expect("bounded lands"),
        );
    }
    let before = engine.objects_in(library).len();
    let mut incarnation = sources[0];
    for command in [91, 92] {
        move_to_zone(
            &mut engine,
            incarnation,
            ZoneKind::Hand,
            Some(player),
            ObjectRole::ZoneCard,
            command,
        );
        let hand = super::test_support::object_in(&engine, Some(player), ZoneKind::Hand, SOURCE);
        driver.commit(
            &mut engine,
            player,
            super::MagicCommand::CastSpell { object: hand },
        );
        driver.pass_window(&mut engine);
        let entered = super::test_support::object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
        assert_ne!(entered, incarnation);
        incarnation = entered;
    }
    let stack = engine.location(ZoneKind::Stack, None);
    assert_eq!(engine.objects_in(stack).len(), 2);
    move_to_zone(
        &mut engine,
        incarnation,
        ZoneKind::Graveyard,
        Some(player),
        ObjectRole::ZoneCard,
        93,
    );
    driver.resolve(&mut engine);
    assert_eq!(engine.objects_in(library).len(), before - 1);
    driver.resolve(&mut engine);
    assert_eq!(engine.objects_in(library).len(), before - 2);
    assert!(engine.objects_in(stack).is_empty());
}

pub(super) fn raid_history_counts_declarations_after_the_attacker_leaves_and_expires_next_turn() {
    let (mut engine, _, mut driver, attackers, _) =
        setup_battlefield(MatchId(*b"raid-history-001"), CARDS, &[BEARS], &[]);
    let a = PlayerId(1);
    let b = PlayerId(2);
    assert_eq!(
        engine.rules_query().player_attacked_this_turn(a),
        Some(false)
    );
    assert_eq!(
        engine.rules_query().player_attacked_this_turn(PlayerId(99)),
        None
    );
    declare_attack(&mut engine, &mut driver, attackers[0]);
    assert_eq!(
        engine.rules_query().player_attacked_this_turn(a),
        Some(true)
    );
    assert_eq!(
        engine.rules_query().player_attacked_this_turn(b),
        Some(false)
    );
    move_to_zone(
        &mut engine,
        attackers[0],
        ZoneKind::Graveyard,
        Some(a),
        ObjectRole::ZoneCard,
        91,
    );
    assert_eq!(
        engine.rules_query().player_attacked_this_turn(a),
        Some(true)
    );
    let next_turn = crate::state::TurnId(engine.active_flow().turn.turn.0 + 1);
    let address = engine.state.active_flow_address();
    engine
        .state
        .instances
        .get_mut(address.game)
        .expect("game")
        .flows
        .get_mut(address.flow)
        .expect("flow")
        .turn
        .turn = next_turn;
    assert_eq!(
        engine.rules_query().player_attacked_this_turn(a),
        Some(false)
    );
    // The current controller's history matters, not any surviving attacker.
    let game = engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game");
    let player = game.players.get_mut(&b).expect("player");
    player.turn_usage.turn = next_turn;
    player.turn_usage.attacks_declared = 1_i64.into();
    assert_eq!(
        engine.rules_query().player_attacked_this_turn(a),
        Some(false)
    );
    assert_eq!(
        engine.rules_query().player_attacked_this_turn(b),
        Some(true)
    );
}

pub(super) fn an_empty_attacker_declaration_does_not_satisfy_raid() {
    let (mut engine, _, mut driver, _, _) =
        setup_battlefield(MatchId(*b"raid-empty-00001"), CARDS, &[], &[]);
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        super::MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: Vec::new(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    assert_eq!(
        engine.rules_query().player_attacked_this_turn(PlayerId(1)),
        Some(false)
    );
    assert_eq!(
        engine
            .player(PlayerId(1))
            .expect("player")
            .turn_usage
            .attacks_declared
            .get(),
        0
    );
}

pub(super) fn raid_entry_condition_is_checked_at_trigger_time_and_again_on_resolution() {
    const SOURCE: &str = "00000000-0000-4000-8000-000000003910";
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000003910","name":"Generic Raid Draw Source","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Raid — When this creature enters, if you attacked this turn, draw a card.","keywords":["Raid"],"power":"2","toughness":"3"}"#
    );
    for (index, attacked_at_entry, clear_before_resolution, source_leaves) in [
        (1, false, false, false),
        (2, true, false, false),
        (3, true, true, false),
        (4, true, false, true),
    ] {
        let mut match_bytes = *b"raid-trigger-001";
        match_bytes[15] = index;
        let (mut engine, _, mut driver, sources, _) =
            setup_battlefield(MatchId(match_bytes), &cards, &[SOURCE], &[]);
        let player = PlayerId(1);
        let source = sources[0];
        move_to_zone(
            &mut engine,
            source,
            ZoneKind::Hand,
            Some(player),
            ObjectRole::ZoneCard,
            91,
        );
        let source = super::test_support::object_in(&engine, Some(player), ZoneKind::Hand, SOURCE);
        if attacked_at_entry {
            engine
                .state
                .instances
                .get_mut(engine.state.root_game)
                .expect("game")
                .players
                .get_mut(&player)
                .expect("player")
                .turn_usage
                .attacks_declared = 1_i64.into();
        }
        let library = engine.location(ZoneKind::Library, Some(player));
        let before = engine.objects_in(library).len();
        driver.commit(
            &mut engine,
            player,
            super::MagicCommand::CastSpell { object: source },
        );
        driver.pass_window(&mut engine);
        let stack = engine.location(ZoneKind::Stack, None);
        if !attacked_at_entry {
            assert!(
                engine.objects_in(stack).is_empty(),
                "false condition must not create a trigger"
            );
            assert_eq!(engine.objects_in(library).len(), before);
            continue;
        }
        assert_eq!(engine.objects_in(stack).len(), 1);
        if clear_before_resolution {
            engine
                .state
                .instances
                .get_mut(engine.state.root_game)
                .expect("game")
                .players
                .get_mut(&player)
                .expect("player")
                .turn_usage
                .attacks_declared = 0_i64.into();
        }
        if source_leaves {
            let source =
                super::test_support::object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
            move_to_zone(
                &mut engine,
                source,
                ZoneKind::Graveyard,
                Some(player),
                ObjectRole::ZoneCard,
                92,
            );
        }
        driver.resolve(&mut engine);
        assert_eq!(
            engine.objects_in(library).len(),
            before - usize::from(!clear_before_resolution)
        );
    }
}

pub(super) fn raid_mixed_mana_trigger_keeps_every_color_in_one_committed_pool_change() {
    const SOURCE: &str = "00000000-0000-4000-8000-000000003911";
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000003911","name":"Generic Raid Mana Source","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Raid — When this creature enters, if you attacked this turn, add {R}{W}{B}.","keywords":["Raid"],"power":"2","toughness":"3"}"#
    );
    let (mut engine, _, mut driver, sources, _) =
        setup_battlefield(MatchId(*b"raid-mana-000001"), &cards, &[SOURCE], &[]);
    let player = PlayerId(1);
    move_to_zone(
        &mut engine,
        sources[0],
        ZoneKind::Hand,
        Some(player),
        ObjectRole::ZoneCard,
        91,
    );
    let source = super::test_support::object_in(&engine, Some(player), ZoneKind::Hand, SOURCE);
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&player)
        .expect("player")
        .turn_usage
        .attacks_declared = 1_i64.into();
    driver.commit(
        &mut engine,
        player,
        super::MagicCommand::CastSpell { object: source },
    );
    driver.pass_window(&mut engine);
    driver.resolve(&mut engine);
    let mana = &engine.player(player).expect("player").mana;
    for kind in [
        crate::state::ManaKind::Red,
        crate::state::ManaKind::White,
        crate::state::ManaKind::Black,
    ] {
        assert_eq!(
            mana.iter()
                .filter(|unit| unit.kind == kind)
                .map(|unit| unit.amount.get())
                .sum::<i64>(),
            1
        );
    }
    assert_eq!(mana.iter().map(|unit| unit.amount.get()).sum::<i64>(), 3);
}
