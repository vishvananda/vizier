use super::*;
use crate::game::test_support::{Driver, object_in};
use crate::{CardPack, MagicCommand, PuzzleCard, PuzzleSetup, Target};

fn setup(amount: u32, effect: bool, payoff: &str) -> (MagicEngine, Driver, ObjectId) {
    let subject = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f104", "name":"Generic Tribute Subject", "layout":"normal", "type_line":"Creature", "mana_cost":"{0}", "oracle_text":format!("Tribute {amount}\nWhen this creature enters, if tribute wasn't paid, {payoff}"), "power":"2", "toughness":"3"});
    let revival = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f105", "name":"Generic Revival", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{0}", "oracle_text":"Return target creature card from your graveyard to the battlefield."});
    let pack = CardPack::from_json_lines(&format!("{subject}\n{revival}")).unwrap();
    let zone = if effect {
        ZoneKind::Graveyard
    } else {
        ZoneKind::Hand
    };
    let cards = [
        ("Generic Tribute Subject", zone),
        ("Generic Revival", ZoneKind::Hand),
    ]
    .into_iter()
    .map(|(name, zone)| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let mut engine = MagicEngine::new_puzzle(
        vizier_core::MatchId([104; 16]),
        [104; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let subject = object_in(
        &engine,
        Some(PlayerId(1)),
        zone,
        "00000000-0000-4000-8000-00000000f104",
    );
    (engine, driver, subject)
}

pub(crate) fn opponent_settles_tribute_before_spell_and_effect_entry() {
    unpaid_haste_expires_at_cleanup();
    for amount in [0, 3] {
        for paid in [0, 1] {
            for effect in [false, true] {
                let (mut engine, mut driver, subject) = setup(amount, effect, "you gain 4 life.");
                if effect {
                    let revival = object_in(
                        &engine,
                        Some(PlayerId(1)),
                        ZoneKind::Hand,
                        "00000000-0000-4000-8000-00000000f105",
                    );
                    driver.cast_target(&mut engine, PlayerId(1), revival, Target::Object(subject));
                } else {
                    driver.commit(
                        &mut engine,
                        PlayerId(1),
                        MagicCommand::CastSpell { object: subject },
                    );
                }
                driver.pass_holder(&mut engine);
                let outcome = driver.pass_holder(&mut engine);
                let MagicOutcome::Suspended(opponent) = outcome else {
                    panic!("opponent choice: {outcome:?}");
                };
                assert_eq!(opponent.player, PlayerId(1));
                roots(&engine, Some(PlayerId(1)));
                driver.checkpoint(&engine);
                let outcome = driver.submit(
                    &mut engine,
                    PlayerId(1),
                    opponent.choose_single(Target::Player(PlayerId(2))).unwrap(),
                    String::new(),
                );
                let MagicOutcome::SuspendedVariables(payment) = outcome else {
                    panic!("payment choice: {outcome:?}");
                };
                assert_eq!(payment.player, PlayerId(2));
                assert_eq!(
                    (
                        payment.variables[0].minimum.get(),
                        payment.variables[0].maximum.get()
                    ),
                    (0, 1)
                );
                roots(&engine, Some(PlayerId(2)));
                driver.checkpoint(&engine);
                for (player, revision) in [
                    (PlayerId(1), payment.expected_revision),
                    (
                        PlayerId(2),
                        vizier_core::StateRevision(payment.expected_revision.0 + 1),
                    ),
                ] {
                    let before = engine.serialization_record();
                    let outcome = driver.submit(
                        &mut engine,
                        player,
                        MagicCommand::ChooseVariables {
                            decision_id: payment.id,
                            decision_revision: revision,
                            variables: vec![crate::VariableSelection {
                                variable: crate::state::VariableId(0),
                                value: paid.into(),
                            }],
                        },
                        String::new(),
                    );
                    assert!(matches!(outcome, MagicOutcome::Rejected(_)));
                    assert_eq!(engine.serialization_record(), before);
                }
                driver.commit(
                    &mut engine,
                    PlayerId(2),
                    MagicCommand::ChooseVariables {
                        decision_id: payment.id,
                        decision_revision: payment.expected_revision,
                        variables: vec![crate::VariableSelection {
                            variable: crate::state::VariableId(0),
                            value: paid.into(),
                        }],
                    },
                );
                let entered = object_in(
                    &engine,
                    None,
                    ZoneKind::Battlefield,
                    "00000000-0000-4000-8000-00000000f104",
                );
                assert_eq!(
                    engine
                        .state
                        .objects()
                        .get(entered)
                        .unwrap()
                        .counters
                        .get(&super::super::PLUS_ONE_PLUS_ONE_COUNTER)
                        .copied()
                        .unwrap_or(GameInt::ZERO)
                        .get(),
                    i64::from(amount) * paid
                );
                if paid == 0 {
                    driver.resolve(&mut engine);
                }
                assert_eq!(
                    engine.player(PlayerId(1)).unwrap().life.get(),
                    if paid == 0 { 24 } else { 20 }
                );
                roots(&engine, None);
            }
        }
    }
}

fn roots(engine: &MagicEngine, chooser: Option<PlayerId>) {
    for player in [PlayerId(1), PlayerId(2)] {
        let mut projection = crate::ViewerProjection::for_player_view(player, 7);
        let observation = crate::recipient::ObservationCursor::new(
            crate::recipient::StreamScope {
                session: engine.match_id().0,
                recipient: player,
                rules: engine.card_pack().ruleset().hash(),
                content: engine.card_pack().canonical_hash(),
                schema: crate::recipient::CURSOR_SCHEMA,
            },
            crate::recipient::Position {
                sequence: 0,
                digest: vizier_core::Hash256::ZERO,
            },
        )
        .unwrap();
        let view = engine
            .player_view(&mut projection, observation, |owner, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(owner.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .unwrap();
        let graph = view.recipient().graph();
        if chooser.is_some_and(|chooser| chooser != player) && graph.pending_entry_values.is_none()
        {
            assert!(graph.pending_variables.is_none());
            continue;
        }
        let hypothesis = crate::game::test_support::recipient_truth(engine, graph);
        let mut root = MagicEngine::from_semantic_graph(
            engine.match_id(),
            [104; 32],
            engine.card_pack().clone(),
            graph,
            &hypothesis,
        )
        .unwrap_or_else(|e| panic!("recipient {player:?}, chooser {chooser:?}: {e:?}"));
        let mut driver = Driver::new();
        if let Some(cursor) = root.in_flight.as_ref() {
            driver.next_command = cursor.meta.command_id.0;
        }
        if let Some(MagicOutcome::Suspended(choice)) = root.pending_entry_value_decision() {
            let result = driver.submit(
                &mut root,
                player,
                choice.choose_single(Target::Player(PlayerId(2))).unwrap(),
                String::new(),
            );
            assert!(
                if chooser == Some(player) {
                    matches!(result, MagicOutcome::SuspendedVariables(_))
                } else {
                    matches!(result, MagicOutcome::Rejected(_))
                },
                "recipient opponent: {result:?}"
            );
        } else if let Some(choice) = root.pending_variable_decision() {
            assert_eq!(choice.player, player);
            let mut forged = graph.clone();
            forged.pending_variables.as_mut().unwrap().entry_values =
                vec![Some(crate::SemanticEntryValue::Player(PlayerId(1)))];
            assert!(
                MagicEngine::from_semantic_graph(
                    engine.match_id(),
                    [104; 32],
                    engine.card_pack().clone(),
                    &forged,
                    &hypothesis
                )
                .is_err()
            );
            driver.commit(
                &mut root,
                player,
                MagicCommand::ChooseVariables {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    variables: vec![crate::VariableSelection {
                        variable: crate::state::VariableId(0),
                        value: 0.into(),
                    }],
                },
            );
        }
    }
}

fn unpaid_haste_expires_at_cleanup() {
    let (mut engine, mut driver, subject) = setup(3, false, "it gains haste until end of turn.");
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: subject },
    );
    driver.pass_holder(&mut engine);
    let MagicOutcome::Suspended(opponent) = driver.pass_holder(&mut engine) else {
        panic!("opponent decision");
    };
    let MagicOutcome::SuspendedVariables(payment) = driver.submit(
        &mut engine,
        PlayerId(1),
        opponent.choose_single(Target::Player(PlayerId(2))).unwrap(),
        String::new(),
    ) else {
        panic!("payment decision");
    };
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::ChooseVariables {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            variables: vec![crate::VariableSelection {
                variable: crate::state::VariableId(0),
                value: 0.into(),
            }],
        },
    );
    driver.resolve(&mut engine);
    let entered = object_in(
        &engine,
        None,
        ZoneKind::Battlefield,
        "00000000-0000-4000-8000-00000000f104",
    );
    let haste = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Haste")
        .unwrap();
    assert!(
        engine
            .current_characteristics(entered)
            .unwrap()
            .keywords
            .contains(&haste)
    );
    driver.finish_turn(&mut engine);
    assert!(
        !engine
            .current_characteristics(entered)
            .unwrap()
            .keywords
            .contains(&haste)
    );
}
