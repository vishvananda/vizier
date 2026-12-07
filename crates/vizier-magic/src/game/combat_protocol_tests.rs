use super::*;

#[test]
fn lightning_bolt_marks_and_kills_a_bear() {
    let red = patterned_deck(MOUNTAIN, BOLT);
    let green = patterned_deck(FOREST, BEARS);
    let mut engine = engine_with_decks(MatchId(*b"bolt-bear-test01"), &red, &green);
    let initial = engine.state.clone();
    let mut driver = Driver::new();
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);

    play_land(&mut engine, &mut driver, p1, MOUNTAIN);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    play_land(&mut engine, &mut driver, p2, FOREST);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    play_land(&mut engine, &mut driver, p1, MOUNTAIN);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    play_land(&mut engine, &mut driver, p2, FOREST);
    let bear = cast_bear(&mut engine, &mut driver, p2);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);

    let mut projection = ViewerProjection::new(p1, 1);
    let before = engine.project_with(&mut projection);
    let bear_handle = before
        .battlefield
        .iter()
        .find(|permanent| permanent.controller == p2 && permanent.power == Some(2))
        .expect("visible bear")
        .handle;
    let mountain = object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN);
    driver.commit(
        &mut engine,
        p1,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: mountain,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let bolt = object_in(&engine, Some(p1), ZoneKind::Hand, BOLT);
    driver.cast_target(&mut engine, p1, bolt, Target::Object(bear));
    let spell = object_in(&engine, None, ZoneKind::Stack, BOLT);
    driver.pass_window(&mut engine);
    let _ = engine.project_with(&mut projection);

    let damage = engine
        .batches()
        .last()
        .expect("bolt resolution batch")
        .events
        .iter()
        .map(|event| &event.kind)
        .find_map(|mutation| match mutation {
            MagicEventKind::DamageDealt(damage) => Some(damage),
            _ => None,
        })
        .expect("semantic spell damage");
    assert_eq!(damage.assignments[0].source, ObjectReference::Live(spell));
    assert!(!damage.assignments[0].combat);
    assert!(matches!(
        damage.assignments[0].recipients.as_slice(),
        [crate::state::DamageRecipient::Object { object, amount }]
            if *object == bear && amount.get() == 3
    ));
    assert!(engine.state.objects().get(bear).is_none());
    assert_eq!(projection.resolve(bear_handle), None);
    assert_eq!(engine.player(p1).expect("player").life.get(), 20);
    assert_eq!(engine.player(p2).expect("player").life.get(), 20);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(p1)))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(p2)))
            .len(),
        1
    );
    let replay = MagicEngine::production_replay(initial.clone(), engine.batches()).expect("replay");
    assert_eq!(replay, engine.state);
}

#[test]
fn combat_projection_maps_public_assignments_for_both_viewers() {
    let (mut engine, _, mut driver, attacker, blocker) =
        setup_two_bears(MatchId(*b"combat-project-1"));
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    );
    let mut first = ViewerProjection::new(PlayerId(1), 1);
    let mut second = ViewerProjection::new(PlayerId(2), 1);
    let first_view = engine.project_with(&mut first);
    let second_view = engine.project_with(&mut second);
    let first_combat = first_view.combat.expect("combat");
    let second_combat = second_view.combat.expect("combat");

    assert_eq!(
        first.resolve(first_combat.attackers[0].attacker),
        Some(attacker)
    );
    assert_eq!(
        second.resolve(second_combat.attackers[0].attacker),
        Some(attacker)
    );
    assert_eq!(
        first.resolve(first_combat.blockers[0].blocker),
        Some(blocker)
    );
    assert_eq!(
        second.resolve(second_combat.blockers[0].blocker),
        Some(blocker)
    );
}

#[test]
fn combat_declarations_reject_invalid_objects_and_assignments() {
    let (mut engine, _, mut driver, attacker, blocker) =
        setup_two_bears(MatchId(*b"combat-invalid-1"));
    driver.enter_attack_declaration(&mut engine);
    let defender = PlayerId(2);
    let stale_attacker = ObjectId::from_parts(attacker.slot, attacker.generation - 1);
    for attackers in [
        vec![attacker, attacker],
        vec![blocker],
        vec![stale_attacker],
    ] {
        let mut candidate = engine.clone();
        driver.rejected(
            &mut candidate,
            PlayerId(1),
            MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers,
                defender,
                bands: Vec::new(),
            },
            CommandRejection::IllegalAttacker,
        );
    }
    let mut tapped = engine.clone();
    let ObjectRole::Permanent(permanent) = &mut tapped
        .state
        .objects_mut()
        .get_mut(attacker)
        .expect("attacker")
        .role
    else {
        panic!("permanent");
    };
    permanent.tapped = true;
    driver.rejected(
        &mut tapped,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender,
            bands: Vec::new(),
        },
        CommandRejection::IllegalAttacker,
    );

    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender,
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    for blocks in [
        vec![BlockAssignment {
            blocker: attacker,
            attacker,
        }],
        vec![BlockAssignment {
            blocker,
            attacker: blocker,
        }],
        vec![
            BlockAssignment { blocker, attacker },
            BlockAssignment { blocker, attacker },
        ],
    ] {
        let mut candidate = engine.clone();
        driver.rejected(
            &mut candidate,
            PlayerId(2),
            MagicCommand::DeclareBlockers { blocks },
            CommandRejection::IllegalBlocker,
        );
    }
}
