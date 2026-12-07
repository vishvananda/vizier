use super::*;

#[test]
fn editable_damage_defaults_kill_the_largest_creature_first() {
    super::damage_as_unblocked::assert_contract();
    super::super::renown_tests::only_positive_player_combat_damage_observes_renown_and_intervening_if_rechecks();
    super::super::damage_triggers::transform_tests::damage_triggers_follow_current_abilities_after_transform_and_copy();
    super::super::deathtouch_foundation_tests::deathtouch_reduces_lethal_combat_assignment_to_one_only_for_its_source();
    super::super::deathtouch_tests::assert_deathtouch_sets_lethal_assignment_and_damage_provenance(
    );
    for (power, expected_small, expected_large) in [(4, 0, 4), (5, 2, 3)] {
        let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
            MatchId(*b"default-damage01"),
            CARDS,
            &[BEARS],
            &[BEARS, BEARS],
        );
        let attacker = attackers[0];
        declare_attack(&mut engine, &mut driver, attacker);
        change_power_toughness(&mut engine, attacker, power - 2, 4);
        change_power_toughness(&mut engine, blockers[0], -1, 0);
        change_power_toughness(&mut engine, blockers[1], 1, 1);
        driver.commit(
            &mut engine,
            PlayerId(2),
            MagicCommand::DeclareBlockers {
                blocks: blockers
                    .iter()
                    .map(|blocker| BlockAssignment {
                        blocker: *blocker,
                        attacker,
                    })
                    .collect(),
            },
        );
        driver.pass_window(&mut engine);
        let mut projection = ViewerProjection::new(PlayerId(1), 1);
        let view = engine.project_with(&mut projection);
        let offer = view
            .actions
            .iter()
            .find(|offer| offer.kind == VisibleActionKind::AssignCombatDamage)
            .unwrap();
        let choices = offer
            .damage_defaults
            .iter()
            .map(|default| {
                let crate::VisibleTarget::Handle(handle) = default.recipient else {
                    panic!("creature recipient");
                };
                CombatDamageChoice {
                    source: attacker,
                    recipient: CombatDamageTarget::Object(projection.resolve(handle).unwrap()),
                    amount: default.amount,
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(
            choices.iter().map(|choice| choice.amount).sum::<i64>(),
            power
        );
        assert!(choices.iter().any(|choice| choice.recipient
            == CombatDamageTarget::Object(blockers[0])
            && choice.amount == expected_small));
        assert!(choices.iter().any(|choice| choice.recipient
            == CombatDamageTarget::Object(blockers[1])
            && choice.amount == expected_large));
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::AssignCombatDamage {
                assignments: choices,
            },
        );
    }
}

#[test]
fn multiple_blockers_receive_an_unordered_damage_division() {
    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"multi-block-test"),
        CARDS,
        &[BEARS],
        &[BEARS, BEARS],
    );
    let attacker = attackers[0];
    let first_blocker = blockers[0];
    let second_blocker = blockers[1];
    declare_attack(&mut engine, &mut driver, attacker);
    change_power_toughness(&mut engine, attacker, 3, 5);
    let initial = engine.state.clone();
    engine.batches.clear();

    let blocks = vec![
        BlockAssignment {
            blocker: first_blocker,
            attacker,
        },
        BlockAssignment {
            blocker: second_blocker,
            attacker,
        },
    ];
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks },
    );
    driver.pass_window(&mut engine);
    let damage_view = engine.project(PlayerId(1));
    assert!(
        damage_view
            .actions
            .iter()
            .any(|offer| offer.kind == VisibleActionKind::AssignCombatDamage),
        "flow={:?} actions={:?} ambiguous={:?}",
        engine.active_flow(),
        damage_view.actions,
        engine
            .active_flow()
            .combat
            .as_ref()
            .map(|combat| engine.ambiguous_attackers(combat))
    );

    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::AssignCombatDamage {
            assignments: vec![
                CombatDamageChoice {
                    source: attacker,
                    recipient: CombatDamageTarget::Object(first_blocker),
                    amount: 1,
                },
                CombatDamageChoice {
                    source: attacker,
                    recipient: CombatDamageTarget::Object(second_blocker),
                    amount: 4,
                },
            ],
        },
    );
    let damage = engine
        .batches()
        .last()
        .expect("damage batch")
        .events
        .iter()
        .find_map(|event| match &event.kind {
            MagicEventKind::DamageDealt(damage) => Some(damage),
            _ => None,
        })
        .expect("damage event");
    let attacker_damage = damage
        .assignments
        .iter()
        .find(|assignment| assignment.source == ObjectReference::Live(attacker))
        .expect("attacker assignment");
    assert!(matches!(
        attacker_damage.recipients.as_slice(),
        [
            crate::state::DamageRecipient::Object { object: first, amount: first_amount },
            crate::state::DamageRecipient::Object { object: second, amount: second_amount },
        ] if *first == first_blocker
            && first_amount.get() == 1
            && *second == second_blocker
            && second_amount.get() == 4
    ));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn trample_offer_names_its_source_blocker_and_player_recipient() {
    let cards = combat_keyword_cards();
    let (mut engine, _, mut driver, attacker, blocker) =
        setup_two_creatures(MatchId(*b"trample-offer-01"), &cards, TRAMPLER, BEARS);
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    );
    driver.pass_window(&mut engine);

    let view = engine.project(PlayerId(1));
    let offer = view
        .actions
        .iter()
        .find(|offer| offer.kind == VisibleActionKind::AssignCombatDamage)
        .expect("trample assignment offer");
    assert!(offer.source.is_some());
    assert_eq!(offer.object_candidates.len(), 1);
    assert_ne!(offer.source, offer.object_candidates.first().copied());
    assert_eq!(offer.player_candidates, vec![PlayerId(2)]);
}

#[test]
fn combat_keeps_each_declaration_damage_and_end_priority_window() {
    let (mut engine, initial, mut driver, attacker, _) =
        setup_two_bears(MatchId(*b"combat-boundary!"));
    let active = PlayerId(1);
    let defender = PlayerId(2);
    driver.enter_attack_declaration(&mut engine);
    let attack_ordinal = engine.active_flow().turn.step_ordinal;

    driver.commit(
        &mut engine,
        active,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender,
            bands: Vec::new(),
        },
    );
    assert_eq!(
        engine.active_flow().turn.step,
        Some(StepKind::DeclareAttackers)
    );
    assert_eq!(engine.active_flow().turn.step_ordinal, attack_ordinal);
    assert_eq!(
        engine
            .active_flow()
            .combat
            .as_ref()
            .map(|combat| combat.stage),
        Some(CombatStage::AttackersDeclared)
    );
    assert!(matches!(
        engine.active_flow().priority,
        PriorityState::Window { .. }
    ));

    driver.pass_window(&mut engine);
    assert_eq!(
        engine.active_flow().turn.step,
        Some(StepKind::DeclareBlockers)
    );
    assert_eq!(engine.active_flow().turn.step_ordinal, attack_ordinal + 1);
    assert!(matches!(
        engine.active_flow().priority,
        PriorityState::Unavailable
    ));
    driver.commit(
        &mut engine,
        defender,
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    assert_eq!(
        engine.active_flow().turn.step,
        Some(StepKind::DeclareBlockers)
    );
    assert_eq!(
        engine
            .active_flow()
            .combat
            .as_ref()
            .map(|combat| combat.stage),
        Some(CombatStage::BlockersDeclared)
    );
    assert!(matches!(
        engine.active_flow().priority,
        PriorityState::Window { .. }
    ));

    driver.pass_window(&mut engine);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::CombatDamage));
    assert_eq!(engine.active_flow().turn.step_ordinal, attack_ordinal + 2);
    assert_eq!(
        engine
            .active_flow()
            .combat
            .as_ref()
            .map(|combat| combat.stage),
        Some(CombatStage::Damage)
    );
    let damage_batch = engine.batches().last().expect("combat damage batch");
    let turn_event = damage_batch
        .events
        .iter()
        .position(|event| matches!(event.kind, MagicEventKind::TurnChanged { .. }))
        .expect("turn event");
    let damage_event = damage_batch
        .events
        .iter()
        .position(|event| matches!(event.kind, MagicEventKind::DamageDealt(_)))
        .expect("damage event");
    assert!(turn_event < damage_event);

    driver.pass_window(&mut engine);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::EndOfCombat));
    assert_eq!(engine.active_flow().turn.step_ordinal, attack_ordinal + 3);
    assert_eq!(
        engine
            .active_flow()
            .combat
            .as_ref()
            .map(|combat| combat.stage),
        Some(CombatStage::Complete)
    );
    driver.pass_window(&mut engine);
    assert_eq!(engine.active_flow().turn.phase, PhaseKind::PostcombatMain);
    assert_eq!(engine.active_flow().turn.step, None);
    assert!(engine.active_flow().combat.is_none());
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn attacks_alone_finish_game_from_twenty_life() {
    const FINISHER: &str = "00000000-0000-4000-8000-000000000038";
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000038","name":"Test Finisher","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Beast","oracle_text":"","power":"20","toughness":"20","keywords":[],"produced_mana":null}"#,
    );
    let (mut engine, initial, mut driver, attacker, _) =
        setup_two_creatures(MatchId(*b"attack-only-game"), &cards, FINISHER, BEARS);

    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 20);
    declare_attack(&mut engine, &mut driver, attacker);
    resolve_unblocked_combat(&mut engine, &mut driver);
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 0);

    assert!(matches!(engine.state.status, MatchStatus::Ended { .. }));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}
