use super::*;
use crate::game::test_support::{Driver, object_in};
use crate::{CardPack, PuzzleCard, PuzzleSetup};

fn setup(text: &str, zone: ZoneKind) -> (MagicEngine, Driver, ObjectId) {
    let subject = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d084",
        "name":"Generic Devourer", "layout":"normal", "type_line":"Creature", "mana_cost":"{0}",
        "oracle_text":text, "power":"1", "toughness":"2"});
    let food = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d085",
        "name":"Generic Food", "layout":"normal", "type_line":"Creature", "mana_cost":"{0}", "power":"1", "toughness":"1"});
    let revival = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d086",
        "name":"Generic Revival", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{0}",
        "oracle_text":"Return target creature card from your graveyard to the battlefield."});
    let pack = CardPack::from_json_lines(&format!("{subject}\n{food}\n{revival}")).unwrap();
    let cards = [
        ("Generic Devourer", PlayerId(1), zone),
        ("Generic Food", PlayerId(1), ZoneKind::Battlefield),
        ("Generic Food", PlayerId(1), ZoneKind::Battlefield),
        ("Generic Food", PlayerId(2), ZoneKind::Battlefield),
        ("Generic Revival", PlayerId(1), ZoneKind::Hand),
    ]
    .into_iter()
    .map(|(name, owner, zone)| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let mut engine = MagicEngine::new_puzzle(
        vizier_core::MatchId([82; 16]),
        [82; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let object = object_in(
        &engine,
        Some(PlayerId(1)),
        zone,
        "00000000-0000-4000-8000-00000000d084",
    );
    (engine, driver, object)
}

fn begin(engine: &mut MagicEngine, driver: &mut Driver, subject: ObjectId, effect: bool) {
    if effect {
        let revival = object_in(
            engine,
            Some(PlayerId(1)),
            ZoneKind::Hand,
            "00000000-0000-4000-8000-00000000d086",
        );
        driver.cast_target(engine, PlayerId(1), revival, crate::Target::Object(subject));
    } else {
        driver.commit(
            engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: subject },
        );
    }
    assert!(matches!(
        driver.pass_holder(engine),
        MagicOutcome::Committed(_)
    ));
    let outcome = driver.pass_holder(engine);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
        "{outcome:?}"
    );
}

pub(crate) fn devour_optional_multipliers_and_effect_entry_replay() {
    hand_entry_freezes_the_exact_proposal();
    for effect in [false, true] {
        for (multiplier, eaten) in [(0, 2), (1, 0), (1, 2), (2, 2), (3, 1), (12, 2)] {
            let (mut engine, mut driver, subject) = setup(
                &format!("Devour {multiplier}"),
                if effect {
                    ZoneKind::Graveyard
                } else {
                    ZoneKind::Hand
                },
            );
            begin(&mut engine, &mut driver, subject, effect);
            let choice = engine.pending_object_group_decision().unwrap();
            assert_eq!((choice.minimum, choice.maximum), (0, 2));
            assert_eq!(choice.player, PlayerId(1));
            assert!(!choice.candidates.contains(&subject));
            assert_recipient_roots(&engine);
            driver.checkpoint(&engine);
            driver.commit(
                &mut engine,
                choice.player,
                MagicCommand::ChooseObjectGroup {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    objects: choice.candidates[..eaten].to_vec(),
                },
            );
            let entered = object_in(
                &engine,
                None,
                ZoneKind::Battlefield,
                "00000000-0000-4000-8000-00000000d084",
            );
            assert_eq!(
                engine
                    .state
                    .objects()
                    .get(entered)
                    .unwrap()
                    .counters
                    .get(&crate::game::PLUS_ONE_PLUS_ONE_COUNTER)
                    .copied()
                    .unwrap_or(GameInt::ZERO)
                    .get(),
                i64::from(multiplier) * i64::try_from(eaten).unwrap()
            );
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
                    .len(),
                eaten + usize::from(effect)
            );
        }
    }
}

fn hand_entry_freezes_the_exact_proposal() {
    let (engine, _, entrant) = setup("Devour 2", ZoneKind::Hand);
    let movement = crate::game::zone_move::plan(
        engine.rules_query(),
        &TargetRef::Object(entrant),
        engine.location(ZoneKind::Battlefield, None),
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    let initial = InitialPlan {
        lifelink: Vec::new(),
        mutations: vec![ResolutionMutation::ZoneChanges(vec![movement.clone()])],
        ..InitialPlan::default()
    };
    let Err(EvaluationRequest::EntryDevour(mut request)) =
        crate::game::resolution_evaluation::freeze_entry_plan(&engine, initial, false, &[])
            .unwrap()
    else {
        panic!("hand entry should suspend for devour");
    };
    assert!(matches!(
        &request.entry,
        DevourEntry::Effects { complete: false, mutations, .. }
            if mutations == &[ResolutionMutation::ZoneChanges(vec![movement])]
    ));
    let (player, choice) = current(&engine, entrant, &request).unwrap().unwrap();
    assert_eq!(player, PlayerId(1));
    assert_eq!(choice.source, Some(entrant));
    assert_eq!((choice.minimum, choice.maximum), (0, 2));
    assert!(!choice.candidates.contains(&entrant));
    request.answers.push(vec![choice.candidates[0]]);
    assert!(current(&engine, entrant, &request).unwrap().is_none());
    let paid = payments(&engine, &request).unwrap();
    assert_eq!(paid.counters[&entrant], GameInt::new(2));
    assert_eq!(paid.devoured[&entrant], 1);
    assert_eq!(paid.moves[0].object, choice.candidates[0]);
    assert!(paid.reveals.is_empty());
}

pub(crate) fn repeated_devour_uses_each_sacrifice_once_and_rejects_foreign_or_duplicate_choices() {
    let (mut engine, mut driver, subject) = setup("Devour 1\nDevour 3", ZoneKind::Hand);
    begin(&mut engine, &mut driver, subject, false);
    let choice = engine.pending_object_group_decision().unwrap();
    let first = choice.candidates[0];
    let foreign = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| engine.controller(*id) == Some(PlayerId(2)))
        .unwrap();
    let before = engine.state.canonical_hash();
    for objects in [vec![foreign], vec![subject], vec![first, first]] {
        let outcome = driver.submit(
            &mut engine,
            choice.player,
            MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                objects,
            },
            String::new(),
        );
        assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
        assert_eq!(engine.state.canonical_hash(), before);
    }
    let outcome = driver.submit(
        &mut engine,
        choice.player,
        MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![first],
        },
        String::new(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
        "{outcome:?}"
    );
    let next = engine.pending_object_group_decision().unwrap();
    assert_eq!(next.maximum, 1);
    assert!(!next.candidates.contains(&first));
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        next.player,
        MagicCommand::ChooseObjectGroup {
            decision_id: next.id,
            decision_revision: next.expected_revision,
            objects: next.candidates,
        },
    );
    let entered = object_in(
        &engine,
        None,
        ZoneKind::Battlefield,
        "00000000-0000-4000-8000-00000000d084",
    );
    assert_eq!(
        engine.state.objects().get(entered).unwrap().counters
            [&crate::game::PLUS_ONE_PLUS_ONE_COUNTER]
            .get(),
        4
    );
}

fn assert_recipient_roots(engine: &MagicEngine) {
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
            .expect("devour PlayerView");
        let graph = view.recipient().graph().clone();
        let hypothesis = crate::game::test_support::recipient_truth(engine, &graph);
        let mut root = MagicEngine::from_semantic_graph(
            engine.match_id(),
            [82; 32],
            engine.card_pack().clone(),
            &graph,
            &hypothesis,
        )
        .unwrap_or_else(|error| {
            panic!(
                "independent devour recipient root {player:?}, pending {}: {error:?}",
                graph.pending_object_group.is_some()
            )
        });
        #[cfg(feature = "performance-harness")]
        assert_eq!(
            crate::HypotheticalPosition::from_recipient_graph(
                engine.card_pack().clone(),
                &graph,
                &hypothesis,
                [82; 32]
            )
            .unwrap()
            .recipient_graph(player)
            .unwrap(),
            graph
        );
        let choice = root
            .pending_object_group_decision()
            .expect("root devour choice");
        let mut root_driver = Driver::new();
        let outcome = root_driver.submit(
            &mut root,
            player,
            MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                objects: choice.candidates[..1.min(choice.candidates.len())].to_vec(),
            },
            String::new(),
        );
        if player == choice.player {
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
                ),
                "root resume {outcome:?}"
            );
        } else {
            assert!(
                matches!(outcome, MagicOutcome::Rejected(_)),
                "observer authority {outcome:?}"
            );
        }
        let mut malformed = graph.clone();
        malformed.pending_object_group.as_mut().unwrap().maximum += 1;
        assert!(
            MagicEngine::from_semantic_graph(
                engine.match_id(),
                [82; 32],
                engine.card_pack().clone(),
                &malformed,
                &hypothesis
            )
            .is_err()
        );
    }
}

#[test]
fn devour_source_guard_reads_entry_record_for_both_recipients() {
    use crate::game::evaluator::{RuntimeQueries, RuntimeValue};
    use vizier_content_magic::devour_count::{SLOT, positive_source_guard};

    for effect in [false, true] {
        for eaten in [0, 1] {
            let zone = if effect {
                ZoneKind::Graveyard
            } else {
                ZoneKind::Hand
            };
            let (mut engine, mut driver, subject) = setup("Devour 1", zone);
            begin(&mut engine, &mut driver, subject, effect);
            let choice = engine.pending_object_group_decision().unwrap();
            driver.commit(
                &mut engine,
                choice.player,
                MagicCommand::ChooseObjectGroup {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    objects: choice.candidates[..eaten].to_vec(),
                },
            );
            let entered = object_in(
                &engine,
                None,
                ZoneKind::Battlefield,
                "00000000-0000-4000-8000-00000000d084",
            );
            let check = |engine: &MagicEngine, object: ObjectId| {
                let reference = ObjectReference::Live(object);
                assert_eq!(
                    engine
                        .rules_query()
                        .object_stored_integer(&reference, i64::from(SLOT), 0),
                    Some(i64::try_from(eaten).unwrap())
                );
                let program = positive_source_guard();
                let verified = engine.card_pack().ruleset().verify(&program).unwrap();
                assert_eq!(
                    crate::game::condition_program::evaluate(
                        engine.rules_query(),
                        &program,
                        verified,
                        vec![
                            RuntimeValue::Object(reference),
                            RuntimeValue::Player(PlayerId(1))
                        ],
                    )
                    .unwrap(),
                    eaten != 0
                );
            };
            check(&engine, entered);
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
                            region: crate::SemanticRegionHandle(
                                u64::from(owner.0) * 10 + kind as u64 + 1,
                            ),
                            container: None,
                        })
                    })
                    .unwrap();
                let graph = view.recipient().graph().clone();
                let hypothesis = crate::game::test_support::recipient_truth(&engine, &graph);
                let root = MagicEngine::from_semantic_graph(
                    engine.match_id(),
                    [82; 32],
                    engine.card_pack().clone(),
                    &graph,
                    &hypothesis,
                )
                .unwrap();
                let source = object_in(
                    &root,
                    None,
                    ZoneKind::Battlefield,
                    "00000000-0000-4000-8000-00000000d084",
                );
                check(&root, source);
            }
        }
    }
}
