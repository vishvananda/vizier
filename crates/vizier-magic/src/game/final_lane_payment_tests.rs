use super::*;

#[test]
fn phyrexian_cast_payment_uses_the_selected_alternatives_mana_cost() {
    for (cost, swamp, floating, prefer_life, expected_life, expected_mana) in [
        ("{1}{B/P}", false, false, false, 18, 0),
        ("{1}{B/P}", true, false, true, 18, 0),
        ("{B/P}", true, true, true, 18, 1),
        ("{B/P}", true, false, false, 20, 0),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-00000000f304","name":"Chosen Phyrexian Cost","layout":"normal","mana_cost":"{cost}","type_line":"Creature","power":"2","toughness":"2"}}"#
        );
        let pack = oracle_fixture_overlay(&source);
        let mut cards = vec![
            ("Chosen Phyrexian Cost", ZoneKind::Hand),
            ("Forest", ZoneKind::Battlefield),
        ];
        if swamp {
            cards.push(("Swamp", ZoneKind::Battlefield));
        }
        let setup = crate::PuzzleSetup {
            life: [20, 20],
            cards: cards
                .into_iter()
                .map(|(name, zone)| crate::PuzzleCard {
                    definition: pack.id_for_name(name).unwrap(),
                    owner: PlayerId(1),
                    zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        };
        let definition = pack.id_for_name("Chosen Phyrexian Cost").unwrap();
        let mut engine =
            MagicEngine::new_puzzle(MatchId([84; 16]), [84; 32], pack, &setup).unwrap();
        let mut driver = Driver::new();
        if floating {
            let activation = engine
                .available_mana_abilities(PlayerId(1))
                .into_iter()
                .find(|activation| {
                    engine.card_pack().id_for_name("Swamp")
                        == engine.card_definition(activation.source)
                })
                .unwrap();
            driver.commit(
                &mut engine,
                PlayerId(1),
                MagicCommand::ActivateManaAbility { activation },
            );
        }
        driver.checkpoint(&engine);
        let object = *engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .iter()
            .find(|object| engine.card_definition(**object) == Some(definition))
            .unwrap();
        let outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("{cost}: {outcome:?}")
        };
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: if prefer_life {
                    crate::ManaPaymentChoice::PayLife
                } else {
                    crate::ManaPaymentChoice::AutoPay {
                        sacrifices: Vec::new(),
                    }
                },
            },
        );
        let player = engine.player(PlayerId(1)).unwrap();
        assert_eq!(
            player.life.get(),
            expected_life,
            "{cost}, life preference={prefer_life}"
        );
        assert_eq!(
            player
                .mana
                .iter()
                .map(|unit| unit.amount.get())
                .sum::<i64>(),
            expected_mana
        );
    }
}

#[test]
fn transform_activation_can_choose_phyrexian_life_with_mana_available() {
    const RED: &str = "00000000-0000-4000-8000-00000000f303";
    let cards = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/foundation-transform.jsonl"
    ));
    let (mut engine, _, mut driver, first, _) = setup_objects_with_pack(
        MatchId(*b"phyrexian-life01"),
        oracle_fixture_overlay(cards),
        &[RED],
        &[BEARS],
        &[RED],
        &[],
    );
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: first[0],
                ability_ordinal: 0,
            },
        },
        "ActivatePhyrexianTransform".to_owned(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("expected payment choice: {outcome:?}");
    };
    let life_before = engine.player(PlayerId(1)).expect("player").life.get();
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::PayLife,
        },
        "ChoosePhyrexianLife".to_owned(),
    );
    assert!(!matches!(
        outcome,
        MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
    ));
    assert_eq!(
        engine.player(PlayerId(1)).expect("player").life.get(),
        life_before - 2
    );
}

#[test]
fn instructed_payment_projects_production_cancellation_and_recipient_authority() {
    super::spell_contracts::counter_draw_payment_resumes_both_choices_once_after_checkpoint();
    let (mut engine, _, mut driver, _, _) = setup_objects(
        MatchId(*b"word-payment-001"),
        &[WORD_OF_COMMAND],
        &[BEARS, FOREST, FOREST],
        &[],
        &[FOREST, FOREST],
    );
    let game = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(2))
        .unwrap()
        .unlimited_mana = false;
    let word = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, WORD_OF_COMMAND);
    let MagicOutcome::Suspended(targets) = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: word },
        "CastWord".to_owned(),
    ) else {
        panic!("target")
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        targets.choose_single(Target::Player(PlayerId(2))).unwrap(),
    );
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    let selection = suspended_object(pass_once(&mut engine, &mut driver, PlayerId(2)));
    let bears = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, BEARS);
    let MagicOutcome::SuspendedPayment(request) = driver.submit(
        &mut engine,
        PlayerId(2),
        selection.choose(bears).unwrap(),
        "ChooseBears".to_owned(),
    ) else {
        panic!("payment")
    };
    assert!(!request.cancelable);
    assert_eq!(request.authority, PlayerId(1));
    let visible = engine.project(PlayerId(1)).payment.unwrap();
    assert_eq!(visible.cancelable, request.cancelable);
    assert_eq!(visible.authority, request.authority);
    assert_eq!(visible.sources.len(), 2);
    assert!(engine.project(PlayerId(2)).payment.is_none());
    assert_eq!(
        engine.payment_additional_costs_satisfied(PlayerId(1)),
        Some(true)
    );
    assert_eq!(engine.payment_additional_costs_satisfied(PlayerId(2)), None);
    assert!(matches!(
        driver.submit(
            &mut engine,
            PlayerId(2),
            MagicCommand::ChoosePayment {
                decision_id: request.id,
                decision_revision: request.expected_revision,
                choice: crate::ManaPaymentChoice::Cancel,
            },
            "ForbiddenCancel".to_owned()
        ),
        MagicOutcome::Rejected(_)
    ));
}
