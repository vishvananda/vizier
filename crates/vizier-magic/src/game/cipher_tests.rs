use super::*;
const CIPHER: &str = "00000000-0000-4000-8000-000000007299";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007299","name":"Generic Encoded Renewal","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Target player gains 3 life.\nCipher","keywords":["Cipher"]}
{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Generic Encoding Bearer","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"2"}"#;

#[path = "cipher_wire_tests.rs"]
mod wire;

pub(super) fn assert_encoding() {
    wire::assert_roundtrip(SOURCE, CIPHER);
    for encode in [false, true] {
        let (mut engine, _, mut driver, hosts, _) = setup_objects_with_source(
            MatchId(*b"cipher-encode001"),
            SOURCE,
            &[CIPHER, BEARS],
            &[BEARS],
            &[BEARS],
            &[BEARS],
        );
        let game = engine.state.root_game;
        for player in engine
            .state
            .instances
            .get_mut(game)
            .unwrap()
            .players
            .values_mut()
        {
            player.unlimited_mana = false;
        }
        engine.initial_state = crate::game::share_state(engine.state.clone());
        driver.enter_main(&mut engine);
        let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, CIPHER);
        driver.cast_target(&mut engine, PlayerId(1), spell, Target::Player(PlayerId(1)));
        driver.pass_holder(&mut engine);
        let outcome = driver.pass_holder(&mut engine);
        let MagicOutcome::SuspendedObjectChoice(choice) = outcome else {
            panic!("cipher encode: {outcome:?}")
        };
        assert_eq!(choice.candidates, hosts);
        assert!(crate::game::resolution_evaluation::cipher::pending(
            &engine,
            choice.source
        ));
        assert_roots(&engine);
        driver.checkpoint(&engine);
        let command = if encode {
            choice.choose(hosts[0]).unwrap()
        } else {
            choice.cancel()
        };
        driver.commit(&mut engine, PlayerId(1), command);
        assert!(engine.stack_objects().is_empty());
        let expected = if encode {
            engine.location(ZoneKind::Exile, None)
        } else {
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1)))
        };
        assert_eq!(engine.objects_in(expected).len(), 1);
        let abilities = engine.current_characteristics(hosts[0]).unwrap().abilities;
        assert_eq!(
            abilities
                .iter()
                .filter(|id| engine
                    .pack
                    .catalog()
                    .ability(**id)
                    .is_some_and(|a| crate::game::cipher::is_trigger(engine.pack.catalog(), a)))
                .count(),
            usize::from(encode)
        );
        if encode {
            assert_damage_contract(&engine, hosts[0]);
            assert_copy_cast(&mut engine, &mut driver, hosts[0]);
        }
    }
}

fn assert_copy_cast(engine: &mut MagicEngine, driver: &mut Driver, bearer: ObjectId) {
    assert_roots(engine);
    driver.enter_attack_declaration(engine);
    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attackers: vec![bearer],
            defender: PlayerId(2),
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    driver.pass_window(engine);
    driver.commit(
        engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    driver.pass_window(engine);
    assert_eq!(engine.stack_objects().len(), 1, "one cipher damage trigger");
    assert_roots(engine);
    driver.pass_holder(engine);
    let outcome = driver.pass_holder(engine);
    let MagicOutcome::SuspendedObjectChoice(choice) = outcome else {
        panic!("cipher copy cast: {outcome:?}")
    };
    assert_roots(engine);
    driver.checkpoint(engine);
    let command = choice.choose(choice.candidates[0]).unwrap();
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        command,
        "cast encoded card copy".to_owned(),
    );
    let MagicOutcome::Suspended(target) = outcome else {
        panic!("new targets for copy: {outcome:?}")
    };
    assert_roots(engine);
    driver.commit(
        engine,
        PlayerId(1),
        target.choose_single(Target::Player(PlayerId(2))).unwrap(),
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1,
        "encoded original remains"
    );
    assert_eq!(engine.stack_objects().len(), 1, "the new spell was cast");
    assert_roots(engine);
    driver.pass_window(engine);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
}

fn assert_roots(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("cipher recipient graph");
        // Announcement target options follow the ordinary chooser-scoped cast boundary.
        if engine.pending_target_decision().is_some() && graph.pending_targets.is_none() {
            continue;
        }
        let truth = crate::game::test_support::recipient_truth(engine, &graph);
        let result = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([219; 16]),
            [217; 32],
            engine.card_pack().clone(),
            &graph,
            &truth,
        );
        let (mut root, _) = result.unwrap_or_else(|error| {
            panic!("independent cipher recipient root for {viewer:?}: {error:?}")
        });
        assert_eq!(root.stack_objects().len(), engine.stack_objects().len());
        if let Some(choice) = root.pending_object_choice_decision() {
            let command = choice.choose(choice.candidates[0]).expect("root candidate");
            let outcome = Driver::new().submit(
                &mut root,
                choice.player,
                command,
                "resume cipher root".to_owned(),
            );
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
                ),
                "root choice: {outcome:?}"
            );
        }
    }
}

fn assert_damage_contract(engine: &MagicEngine, bearer: ObjectId) {
    use crate::state::{DamageEvent, DamageRecipient, DamageSourceAssignment};
    for (combat, amount, player, source, count) in [
        (false, 2, true, bearer, 0),
        (true, 0, true, bearer, 0),
        (true, 2, false, bearer, 0),
        (true, 2, true, bearer, 1),
    ] {
        let recipient = if player {
            DamageRecipient::Player {
                game: engine.state.root_game,
                player: PlayerId(2),
                amount: amount.into(),
            }
        } else {
            DamageRecipient::Object {
                object: bearer,
                amount: amount.into(),
            }
        };
        let damage = DamageEvent {
            results: Vec::new(),
            assignments: vec![DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat,
                deathtouch: false,
                infect: None,
                recipients: vec![recipient],
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: Vec::new(),
        };
        let mut observed = Vec::new();
        crate::game::damage_triggers::collect(
            engine.rules_query(),
            &damage,
            &std::collections::BTreeMap::default(),
            engine.state.next_event,
            &mut observed,
        )
        .unwrap();
        assert_eq!(observed.len(), count);
    }
}

#[test]
fn concurrent_cipher_links_bind_exact_exiled_and_bearer_incarnations() {
    let (mut engine, _, mut driver, hosts, _) = setup_objects_with_source(
        MatchId(*b"cipher-links0001"),
        SOURCE,
        &[CIPHER, CIPHER, BEARS],
        &[BEARS],
        &[BEARS],
        &[BEARS],
    );
    for player in engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .players
        .values_mut()
    {
        player.unlimited_mana = false;
    }
    engine.initial_state = crate::game::share_state(engine.state.clone());
    driver.enter_main(&mut engine);
    for _ in 0..2 {
        let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, CIPHER);
        driver.cast_target(&mut engine, PlayerId(1), spell, Target::Player(PlayerId(1)));
        driver.pass_holder(&mut engine);
        let MagicOutcome::SuspendedObjectChoice(choice) = driver.pass_holder(&mut engine) else {
            panic!("encoding decision");
        };
        driver.commit(&mut engine, PlayerId(1), choice.choose(hosts[0]).unwrap());
    }
    assert_roots(&engine);
    assert_cipher_count(&engine, hosts[0], 2);
    let encoded = engine.objects_in(engine.location(ZoneKind::Exile, None))[0];
    crate::game::test_support::move_to_zone(
        &mut engine,
        encoded,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        8001,
    );
    assert_cipher_count(&engine, hosts[0], 1);
    let returned = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, CIPHER);
    assert_ne!(returned, encoded);
    crate::game::test_support::move_to_zone(
        &mut engine,
        returned,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        8002,
    );
    assert_cipher_count(&engine, hosts[0], 1);
    let bearer_role = engine.state.active_object(hosts[0]).unwrap().role.clone();
    crate::game::test_support::move_to_zone(
        &mut engine,
        hosts[0],
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        8003,
    );
    let returned = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BEARS);
    crate::game::test_support::move_to_zone(
        &mut engine,
        returned,
        ZoneKind::Battlefield,
        None,
        bearer_role,
        8004,
    );
    let new_bearer = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| matches!(&engine.state.active_object(*id).unwrap().role, ObjectRole::Permanent(state) if state.base_controller == PlayerId(1)))
        .unwrap();
    assert_ne!(new_bearer, hosts[0]);
    assert_cipher_count(&engine, new_bearer, 0);
}

fn assert_cipher_count(engine: &MagicEngine, bearer: ObjectId, count: usize) {
    use crate::state::{DamageEvent, DamageRecipient, DamageSourceAssignment};
    let event = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(bearer),
            combat: true,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game: engine.state.root_game,
                player: PlayerId(2),
                amount: 2.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };
    let mut observed = Vec::new();
    crate::game::damage_triggers::collect(
        engine.rules_query(),
        &event,
        &std::collections::BTreeMap::default(),
        engine.state.next_event,
        &mut observed,
    )
    .unwrap();
    assert_eq!(observed.len(), count);
    let captures = observed
        .iter()
        .map(|trigger| &trigger.captured)
        .collect::<Vec<_>>();
    for (index, capture) in captures.iter().enumerate() {
        assert!(
            !captures[..index].contains(capture),
            "each link keeps its own encoded card"
        );
    }
}
