use super::*;

fn bodyguard_cards() -> String {
    format!("{CARDS}\n{}", bodyguard_card())
}

fn bodyguard_card() -> &'static str {
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000043","name":"Rules Bodyguard","layout":"normal","mana_cost":"{3}{W}{W}","type_line":"Creature — Human","oracle_text":"As long as this creature is untapped, all damage that would be dealt to you by unblocked creatures is dealt to this creature instead.","power":"2","toughness":"5","keywords":[],"produced_mana":null}"#
}

fn marked_damage(engine: &MagicEngine, object: ObjectId) -> i64 {
    match &engine.state.objects().get(object).expect("object").role {
        ObjectRole::Permanent(permanent) => permanent.damage.marked.get(),
        _ => panic!("object is not a permanent"),
    }
}

#[test]
fn one_untapped_bodyguard_redirects_unblocked_combat_damage() {
    let cards = bodyguard_cards();
    let (mut engine, initial, mut driver, attacker, bodyguard) =
        setup_two_creatures(MatchId(*b"bodyguard-one-01"), &cards, BEARS, BODYGUARD);
    declare_attack(&mut engine, &mut driver, attacker);
    resolve_unblocked_combat(&mut engine, &mut driver);

    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 20);
    assert_eq!(marked_damage(&engine, bodyguard), 2);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn tapped_bodyguard_does_not_redirect_damage() {
    let cards = bodyguard_cards();
    let (mut engine, _initial, mut driver, attacker, bodyguard) =
        setup_two_creatures(MatchId(*b"bodyguard-tap-01"), &cards, BEARS, BODYGUARD);
    let ObjectRole::Permanent(permanent) = &mut engine
        .state
        .objects_mut()
        .get_mut(bodyguard)
        .expect("bodyguard")
        .role
    else {
        panic!("bodyguard is not a permanent");
    };
    permanent.tapped = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let initial = engine.state.clone();

    declare_attack(&mut engine, &mut driver, attacker);
    resolve_unblocked_combat(&mut engine, &mut driver);

    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 18);
    assert_eq!(marked_damage(&engine, bodyguard), 0);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn defending_player_chooses_between_multiple_bodyguards() {
    let cards = bodyguard_cards();
    let (mut engine, initial, mut driver, attackers, bodyguards) = setup_battlefield(
        MatchId(*b"bodyguard-many01"),
        &cards,
        &[BEARS],
        &[BODYGUARD, BODYGUARD],
    );
    let attacker = attackers[0];
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    let outcome = driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedDamageOrder(choice) = outcome else {
        panic!("choose a damage replacement: {outcome:?}");
    };
    assert_eq!(choice.player, PlayerId(2));
    assert_eq!(choice.authority, PlayerId(2));
    assert_eq!(choice.options.len(), 2);
    let option = choice
        .options
        .iter()
        .find(|option| option.source == Some(bodyguards[1]))
        .expect("second bodyguard replacement");
    assert_eq!(option.kind, crate::DamageInterceptionKind::Redirection);
    driver.checkpoint(&engine);
    driver.commit(&mut engine, PlayerId(2), choice.choose(option.id).unwrap());

    assert_eq!(marked_damage(&engine, bodyguards[0]), 0);
    assert_eq!(marked_damage(&engine, bodyguards[1]), 2);
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 20);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn blocked_trample_damage_is_not_redirected() {
    let cards = format!("{}\n{}", combat_keyword_cards(), bodyguard_card());
    let (mut engine, initial, mut driver, attackers, defenders) = setup_battlefield(
        MatchId(*b"bodyguard-tramp1"),
        &cards,
        &[TRAMPLER],
        &[BEARS, BODYGUARD],
    );
    let attacker = attackers[0];
    let blocker = defenders[0];
    let bodyguard = defenders[1];
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    );
    driver.pass_window(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::AssignCombatDamage {
            assignments: vec![
                CombatDamageChoice {
                    source: attacker,
                    recipient: CombatDamageTarget::Object(blocker),
                    amount: 2,
                },
                CombatDamageChoice {
                    source: attacker,
                    recipient: CombatDamageTarget::Player(PlayerId(2)),
                    amount: 3,
                },
            ],
        },
    );

    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 17);
    assert_eq!(marked_damage(&engine, bodyguard), 0);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}
