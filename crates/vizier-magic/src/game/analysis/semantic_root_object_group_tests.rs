//! Multi-object choices bind their public candidates to an independent root.

use super::*;
use crate::{MagicCommandMeta, ManaPaymentChoice, PuzzleCard, PuzzleSetup};

const BALANCE_CARDS: &str = r#"{"oracle_id":"17fa98cd-ed8f-483f-9525-7e989a82ebb2","name":"Balance","layout":"normal","mana_cost":"{1}{W}","type_line":"Sorcery","oracle_text":"Each player chooses a number of lands they control equal to the number of lands controlled by the player who controls the fewest, then sacrifices the rest. Players discard cards and sacrifice creatures the same way."}
{"oracle_id":"bc71ebf6-2056-41f7-be35-b2e5c34afa99","name":"Plains","layout":"normal","type_line":"Basic Land — Plains","oracle_text":"{T}: Add {W}.","produced_mana":["W"]}
{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}.","produced_mana":["G"]}
{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}
{"oracle_id":"867def48-4be8-4056-bcf1-d6b00450b9a3","name":"Library of Leng","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"You have no maximum hand size.\nIf an effect causes you to discard a card, discard it, but you may put it on top of your library instead of into your graveyard."}"#;

fn balance_card(definition: crate::DefinitionId, owner: PlayerId, zone: ZoneKind) -> PuzzleCard {
    PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }
}

fn balance_submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    command_id: u64,
    command: MagicCommand,
) -> MagicOutcome {
    engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command_id),
            actor: ActorId(100 + u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        command,
    )
}

fn pending_balance(with_leng: bool) -> MagicEngine {
    let pack = CardPack::from_json_lines(BALANCE_CARDS).expect("Balance pack");
    let balance = pack.id_for_name("Balance").expect("Balance");
    let plains = pack.id_for_name("Plains").expect("Plains");
    let forest = pack.id_for_name("Forest").expect("Forest");
    let bears = pack.id_for_name("Grizzly Bears").expect("Bears");
    let leng = pack.id_for_name("Library of Leng").expect("Leng");
    let mut cards = vec![balance_card(balance, PlayerId(1), ZoneKind::Hand)];
    cards.extend((0..2).map(|_| balance_card(bears, PlayerId(2), ZoneKind::Hand)));
    cards.extend((0..3).map(|_| balance_card(plains, PlayerId(1), ZoneKind::Battlefield)));
    cards.push(balance_card(forest, PlayerId(2), ZoneKind::Battlefield));
    if with_leng {
        cards.push(balance_card(leng, PlayerId(2), ZoneKind::Battlefield));
    }
    for (player, definition) in [(PlayerId(1), plains), (PlayerId(2), forest)] {
        cards.extend((0..10).map(|_| balance_card(definition, player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([102; 16]),
        [102; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("Balance puzzle");
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(matches!(
        balance_submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::CastSpell { object: spell }
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    let payment = engine.pending_payment().expect("payment");
    assert!(matches!(
        balance_submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        balance_submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        balance_submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    engine
}

#[test]
fn balance_sacrifice_rebinds_an_unordered_candidate_domain() {
    let mut engine = pending_balance(false);
    let cursor = engine.in_flight.as_mut().unwrap();
    let crate::game::in_flight::InFlightStage::ObjectGroupChoice { candidates, .. } =
        &mut cursor.stage
    else {
        panic!("sacrifice group")
    };
    candidates.reverse();
    cursor.refresh_hash();
    engine
        .validate_in_flight()
        .expect("same unordered native choice");
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let hypothesis = truth(&engine, &graph);
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([202; 16]),
        [202; 32],
        engine.pack.clone(),
        &graph,
        &hypothesis,
    )
    .expect("rebound sacrifice root");
    let original = HypotheticalPosition::new(engine, 201, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 202, bindings);
    let answers = original.pending_answers(16).unwrap();
    assert!(answers.complete && answers.choices.len() > 1);
    assert_eq!(rebuilt.pending_answers(16).unwrap(), answers);
    for answer in answers.choices {
        let SimulationTransition::Complete {
            position: actual, ..
        } = original.fork_after_answer(&answer, 100_000).unwrap()
        else {
            panic!("native sacrifice")
        };
        let SimulationTransition::Complete {
            position: rebound, ..
        } = rebuilt.fork_after_answer(&answer, 100_000).unwrap()
        else {
            panic!("rebound sacrifice")
        };
        assert_eq!(
            actual.engine.semantic_reference_graph(viewer).unwrap(),
            rebound.engine.semantic_reference_graph(viewer).unwrap()
        );
    }
    for duplicate in [false, true] {
        let mut invalid = graph.clone();
        let candidates = &mut invalid.pending_object_group.as_mut().unwrap().candidates;
        if duplicate {
            candidates.push(candidates[0]);
        } else {
            candidates.pop();
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([203; 16]),
                [203; 32],
                original.engine.pack.clone(),
                &invalid,
                &hypothesis,
            )
            .is_err()
        );
    }
}

#[test]
fn balance_object_group_view_binds_ordered_candidates() {
    let engine = pending_balance(false);
    let player = projected_view(&engine, PlayerId(1));
    assert_changed_decision_rejected(
        engine.card_pack(),
        &player,
        "decision.object_group.options",
        |view| {
            let choice = view.object_group.as_mut().expect("Balance choice");
            assert!(choice.candidates.len() > 1);
            choice.candidates.reverse();
        },
    );
}

#[test]
fn prior_group_labels_cannot_claim_another_player() {
    let mut engine = pending_balance(false);
    let land = engine.pending_object_group_decision().expect("land choice");
    assert!(matches!(
        balance_submit(
            &mut engine,
            PlayerId(1),
            3,
            land.choose(land.candidates[..2].to_vec())
                .expect("land answer"),
        ),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    let player = projected_view(&engine, PlayerId(2));
    let selected = player
        .recipient()
        .graph()
        .pending_object_group
        .as_ref()
        .expect("hand choice")
        .prior[0]
        .selected
        .iter()
        .map(|handle| handle.0)
        .collect::<Vec<_>>();
    for forged_player in [PlayerId(0), PlayerId(2), PlayerId(99)] {
        assert_changed_decision_rejected(
            engine.card_pack(),
            &player,
            "decision.object_group.options",
            |view| {
                view.object_group
                    .as_mut()
                    .expect("hand choice")
                    .prior_selections
                    .push(crate::VisibleObjectGroupSelection {
                        player: forged_player,
                        objects: selected.clone(),
                    });
            },
        );
    }
}

fn assert_forged_prior_players_rejected(
    engine: &MagicEngine,
    graph: &crate::SemanticReferenceGraph,
) {
    let hypothesis = truth(engine, graph);
    let prior = graph
        .pending_object_group
        .as_ref()
        .map(|choice| &choice.prior)
        .or_else(|| {
            graph
                .pending_discard_placement
                .as_ref()
                .map(|choice| &choice.prior)
        })
        .expect("retained group choices");
    for index in 0..prior.len() {
        for forged_player in [
            PlayerId(0),
            PlayerId(3 - prior[index].decision_player.0),
            PlayerId(99),
        ] {
            let mut forged = graph.clone();
            let choices = if let Some(choice) = &mut forged.pending_object_group {
                &mut choice.prior
            } else {
                &mut forged
                    .pending_discard_placement
                    .as_mut()
                    .expect("placement")
                    .prior
            };
            choices[index].decision_player = forged_player;
            assert!(
                MagicEngine::from_semantic_graph_with_bindings(
                    MatchId([171; 16]),
                    [172; 32],
                    engine.card_pack().clone(),
                    &forged,
                    &hypothesis,
                )
                .is_err(),
                "accepted forged subject {forged_player:?} at {index}"
            );
        }
    }
}

#[test]
fn a_prior_group_subject_must_be_a_view_participant() {
    let mut engine = pending_balance(false);
    let land = engine.pending_object_group_decision().expect("land choice");
    assert!(matches!(
        balance_submit(
            &mut engine,
            PlayerId(1),
            3,
            land.choose(land.candidates[..2].to_vec())
                .expect("land answer"),
        ),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    let player = projected_view(&engine, PlayerId(2));
    for unknown in [PlayerId(0), PlayerId(99)] {
        let mut graph = player.recipient().graph().clone();
        graph
            .pending_object_group
            .as_mut()
            .expect("hand choice")
            .prior[0]
            .decision_player = unknown;
        let checkpoint = crate::RecipientCheckpoint::new(
            player.recipient().knowledge().clone(),
            graph,
            player.recipient().rights().clone(),
        )
        .expect("checkpoint shape");
        assert_eq!(
            crate::PlayerView::from_parts(
                engine.card_pack(),
                player.match_id(),
                player.projection_epoch(),
                player.view().clone(),
                checkpoint,
                (
                    player.text_recipes().clone(),
                    player.trigger_text_recipes().clone()
                ),
                player.decision_parent(),
            ),
            Err(crate::PlayerViewError::InconsistentFact(
                "decision.object_group.prior_player"
            ))
        );
    }
}

#[test]
fn balance_public_land_group_builds_an_independent_root() {
    let engine = pending_balance(false);
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph
        .pending_object_group
        .as_ref()
        .expect("Balance land choice");
    assert_eq!(
        choice.kind,
        crate::ObjectGroupChoiceKind::SacrificePermanents
    );
    assert_eq!((choice.minimum, choice.maximum), (2, 2));
    assert_eq!(choice.candidates.len(), 3);
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([103; 16]),
        [103; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 102, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 103, bindings);
    let answers = original.pending_answers(64).expect("answers");
    assert_eq!(rebuilt.pending_answers(64).expect("root answers"), answers);
    let answer = answers.choices.into_iter().find(|answer| {
        matches!(&answer.kind, crate::SemanticDecisionKind::Objects { objects, .. } if objects.len() == 2)
    }).expect("land selection");
    let actual = original
        .fork_after_answer(&answer, 100_000)
        .expect("original answer");
    let hypothetical = rebuilt
        .fork_after_answer(&answer, 100_000)
        .expect("root answer");
    let (
        SimulationTransition::Complete {
            position: actual, ..
        },
        SimulationTransition::Complete {
            position: hypothetical,
            ..
        },
    ) = (actual, hypothetical)
    else {
        panic!("Balance answer did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("root result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original result")
    );
}

#[test]
fn balance_rebinds_public_land_history_before_private_hand_choice() {
    let mut engine = pending_balance(false);
    let land = engine
        .pending_object_group_decision()
        .expect("land decision");
    let outcome = balance_submit(
        &mut engine,
        PlayerId(1),
        3,
        MagicCommand::ChooseObjectGroup {
            decision_id: land.id,
            decision_revision: land.expected_revision,
            objects: land.candidates[..2].to_vec(),
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
        "{outcome:?}"
    );
    let viewer = PlayerId(2);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph.pending_object_group.as_ref().expect("hand choice");
    assert_eq!(choice.kind, crate::ObjectGroupChoiceKind::CleanupDiscard);
    assert_eq!(choice.prior.len(), 1);
    assert_eq!(choice.prior[0].decision_player, PlayerId(1));
    assert_forged_prior_players_rejected(&engine, &graph);
    assert_eq!(choice.prior[0].selected.len(), 2);
    assert!(
        choice.prior[0]
            .selected
            .iter()
            .all(|handle| graph.battlefield.iter().any(|row| row.handle == *handle))
    );
    assert!(
        choice
            .candidates
            .iter()
            .all(|handle| graph.recipient_hand.iter().any(|row| row.handle == *handle))
    );
    let player = projected_view(&engine, viewer);
    assert!(
        player
            .view()
            .object_group
            .as_ref()
            .expect("hand choice")
            .prior_selections
            .is_empty()
    );
    let mut wrong_prior = choice.prior[0]
        .selected
        .iter()
        .map(|handle| handle.0)
        .collect::<Vec<_>>();
    wrong_prior.reverse();
    assert_changed_decision_rejected(
        engine.card_pack(),
        &player,
        "decision.object_group.options",
        |view| {
            view.object_group
                .as_mut()
                .expect("hand choice")
                .prior_selections
                .push(crate::VisibleObjectGroupSelection {
                    player: PlayerId(1),
                    objects: wrong_prior,
                });
        },
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("opponent graph");
    assert!(opponent.pending && opponent.pending_object_group.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([104; 16]),
        [104; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 104, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 105, bindings);
    let answers = original.pending_answers(64).expect("answers");
    assert_eq!(rebuilt.pending_answers(64).expect("root answers"), answers);
    let answer = answers.choices.into_iter().find(|answer| {
        matches!(&answer.kind, crate::SemanticDecisionKind::Objects { objects, .. } if objects.len() == 2)
    }).expect("discard selection");
    let actual = original
        .fork_after_answer(&answer, 100_000)
        .expect("original answer");
    let hypothetical = rebuilt
        .fork_after_answer(&answer, 100_000)
        .expect("root answer");
    let (
        SimulationTransition::Complete {
            position: actual, ..
        },
        SimulationTransition::Complete {
            position: hypothetical,
            ..
        },
    ) = (actual, hypothetical)
    else {
        panic!("Balance answer did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("root result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original result")
    );
}

#[test]
fn unordered_spell_discard_accepts_rebound_candidate_order() {
    let mut engine = pending_balance(false);
    let land = engine.pending_object_group_decision().expect("land choice");
    let outcome = balance_submit(
        &mut engine,
        PlayerId(1),
        3,
        land.choose(land.candidates[..2].to_vec())
            .expect("land answer"),
    );
    assert!(matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)));
    let viewer = PlayerId(2);
    let mut graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph.pending_object_group.as_mut().expect("hand choice");
    assert_eq!(choice.kind, crate::ObjectGroupChoiceKind::CleanupDiscard);
    assert!(!choice.ordered);
    choice.candidates.reverse();
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([196; 16]),
        [196; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("unordered root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let answers = HypotheticalPosition::new(root, 196, bindings)
        .pending_answers(64)
        .expect("legal answers");
    assert!(!answers.choices.is_empty());
}

#[test]
fn balance_discard_placement_rebuilds_and_resumes_from_chooser_view() {
    let mut engine = pending_balance(true);
    let land = engine.pending_object_group_decision().expect("land choice");
    let outcome = balance_submit(
        &mut engine,
        PlayerId(1),
        3,
        land.choose(land.candidates[..2].to_vec())
            .expect("land answer"),
    );
    assert!(matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)));
    let hand = engine.pending_object_group_decision().expect("hand choice");
    let outcome = balance_submit(
        &mut engine,
        PlayerId(2),
        3,
        hand.choose(hand.candidates.clone()).expect("hand answer"),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedDiscardPlacement(_)),
        "{outcome:?}"
    );
    let viewer = PlayerId(2);
    let view = projected_view(&engine, viewer);
    let presented = view.recipient().graph();
    let choice = presented
        .pending_discard_placement
        .as_ref()
        .expect("Balance placement continuation");
    assert_eq!(choice.cards.len(), 2);
    assert_eq!(choice.prior.len(), 2);
    assert_eq!(
        choice
            .prior
            .iter()
            .map(|choice| choice.decision_player)
            .collect::<Vec<_>>(),
        [PlayerId(1), PlayerId(2)]
    );
    assert_forged_prior_players_rejected(&engine, presented);
    assert_eq!(
        view.view()
            .discard_placement
            .as_ref()
            .expect("visible decision")
            .cards,
        choice
            .cards
            .iter()
            .map(|handle| handle.0)
            .collect::<Vec<_>>()
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("opponent graph");
    assert!(opponent.pending && opponent.pending_discard_placement.is_none());
    let graph = engine
        .semantic_reference_graph(viewer)
        .expect("search graph");
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([106; 16]),
        [106; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent placement root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine.clone(), 106, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 107, bindings);
    let actions = original.legal_actions(16).expect("placement actions");
    assert_eq!(
        rebuilt.legal_actions(16).expect("root actions").actions,
        actions.actions
    );
    let action = actions
        .actions
        .iter()
        .find(|action| {
            matches!(
                action.kind,
                crate::SimulationActionKind::ChooseDiscardPlacement(_)
            )
        })
        .expect("ordered placement action");
    let (
        SimulationTransition::Complete {
            position: actual, ..
        },
        SimulationTransition::Complete {
            position: hypothetical,
            ..
        },
    ) = (
        original
            .fork_after(action, 100_000)
            .expect("original action"),
        rebuilt.fork_after(action, 100_000).expect("root action"),
    )
    else {
        panic!("Balance placement action did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("action root result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("action original result")
    );
    let answers = original.pending_answers(16).expect("placement answers");
    assert_eq!(rebuilt.pending_answers(16).expect("root answers"), answers);
    assert!(answers.choices.iter().all(|answer| {
        matches!(
            answer.kind,
            crate::SemanticDecisionKind::DiscardPlacement(_)
        )
    }));
    let answer = answers.choices.last().expect("ordered subset");
    let actual = original
        .fork_after_answer(answer, 100_000)
        .expect("original resume");
    let hypothetical = rebuilt
        .fork_after_answer(answer, 100_000)
        .expect("root resume");
    let (
        SimulationTransition::Complete {
            position: actual, ..
        },
        SimulationTransition::Complete {
            position: hypothetical,
            ..
        },
    ) = (actual, hypothetical)
    else {
        panic!("Balance placement answer did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("root result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original result")
    );
    let mut forged = graph.clone();
    forged
        .pending_discard_placement
        .as_mut()
        .expect("choice")
        .cards
        .reverse();
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([107; 16]),
            [107; 32],
            engine.pack.clone(),
            &forged,
            &truth(&engine, &graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let mut forged = graph.clone();
    forged
        .pending_discard_placement
        .as_mut()
        .expect("choice")
        .prior[1]
        .selected
        .clear();
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([108; 16]),
            [108; 32],
            engine.pack.clone(),
            &forged,
            &truth(&engine, &graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    assert_changed_decision_rejected(
        engine.card_pack(),
        &view,
        "decision.discard_placement.cards",
        |visible| {
            visible
                .discard_placement
                .as_mut()
                .expect("choice")
                .cards
                .reverse();
        },
    );
}

#[test]
fn triggered_object_cost_builds_an_independent_recipient_root() {
    let (engine, _, _, decision) = crate::game::tests::resolution_object_payment::pending();
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph.pending_object_group.as_ref().expect("object group");
    assert_eq!(choice.kind, crate::ObjectGroupChoiceKind::CostPayment);
    assert_eq!(choice.candidates.len(), decision.candidates.len());
    assert!(
        choice
            .candidates
            .iter()
            .all(|handle| graph.battlefield.iter().any(|row| row.handle == *handle))
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opponent");
    assert!(opponent.pending && opponent.pending_object_group.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([101; 16]),
        [101; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 100, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 101, bindings);
    let answers = original.pending_answers(64).expect("answers");
    assert_eq!(rebuilt.pending_answers(64).expect("root answers"), answers);
    let answer = answers.choices.into_iter().find(|answer| {
        matches!(&answer.kind, crate::SemanticDecisionKind::Objects { objects, .. } if objects.len() == choice.candidates.len())
    }).expect("object group answer");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(&answer, 100_000)
        .expect("original answer")
    else {
        panic!("original answer did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(&answer, 100_000)
        .expect("root answer")
    else {
        panic!("root answer did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("root result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original result")
    );
}

const DREADNOUGHT_CARDS: &str = r#"{"oracle_id":"a7950edb-5670-46fd-a30e-0fe888a5a32b","name":"Phyrexian Dreadnought","layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Phyrexian Dreadnought","oracle_text":"Trample\nWhen this creature enters, sacrifice it unless you sacrifice any number of creatures with total power 12 or greater.","power":"12","toughness":"12","keywords":["Trample"]}
{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}
{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}.","produced_mana":["G"]}"#;

#[test]
fn tested_sacrifice_choice_rebuilds_and_offers_only_eligible_answers() {
    let pack = crate::game::test_support::oracle_fixture_pack(DREADNOUGHT_CARDS);
    let dreadnought = pack.id_for_name("Phyrexian Dreadnought").unwrap();
    let bears = pack.id_for_name("Grizzly Bears").unwrap();
    let forest = pack.id_for_name("Forest").unwrap();
    let mut cards = vec![
        balance_card(dreadnought, PlayerId(1), ZoneKind::Hand),
        balance_card(forest, PlayerId(1), ZoneKind::Battlefield),
        balance_card(bears, PlayerId(1), ZoneKind::Battlefield),
        balance_card(bears, PlayerId(1), ZoneKind::Battlefield),
        balance_card(bears, PlayerId(2), ZoneKind::Battlefield),
    ];
    for player in [PlayerId(1), PlayerId(2)] {
        cards.extend((0..10).map(|_| balance_card(forest, player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([211; 16]),
        [211; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(matches!(
        balance_submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::CastSpell { object: spell }
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    let payment = engine.pending_payment().unwrap();
    assert!(matches!(
        balance_submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay()
            }
        ),
        MagicOutcome::Committed(_)
    ));
    for (id, player) in [(2, PlayerId(1)), (3, PlayerId(2)), (4, PlayerId(1))] {
        assert!(matches!(
            balance_submit(&mut engine, player, id, MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    assert!(matches!(
        balance_submit(&mut engine, PlayerId(2), 5, MagicCommand::PassPriority),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    let viewer = PlayerId(1);
    // Keep the handles issued in this view for both independent simulations.
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = try_projected_view_with_projection(&engine, viewer, &mut projection).unwrap();
    let native_bindings = engine
        .state
        .objects()
        .iter()
        .filter_map(|(object, _)| {
            projection
                .issued_handle(object)
                .map(|handle| (crate::AnalysisHandle(handle), object))
        })
        .collect::<BTreeMap<_, _>>();
    let graph = view.recipient().graph();
    let choice = graph
        .pending_object_group
        .as_ref()
        .expect("sacrifice group");
    assert_eq!(
        choice.kind,
        crate::ObjectGroupChoiceKind::SacrificePermanents
    );
    assert_eq!(choice.candidates.len(), 3);
    let opponent = projected_view(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().pending_object_group.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([212; 16]),
        [212; 32],
        engine.pack.clone(),
        graph,
        &truth(&engine, graph),
    )
    .expect("independent recipient root");
    let (context, _) =
        crate::game::analysis::simulation_actions::Context::semantic_seed(&root, &bindings, viewer)
            .unwrap();
    assert_eq!(super::super::export(&root, &context).unwrap(), *graph);
    let source = *choice
        .candidates
        .iter()
        .find(|handle| root.card_definition(*bindings.get(*handle).unwrap()) == Some(dreadnought))
        .expect("eligible source");
    let mut forged = graph.clone();
    let forged_candidates = &mut forged.pending_object_group.as_mut().unwrap().candidates;
    forged_candidates.push(forged_candidates[0]);
    assert!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([213; 16]),
            [213; 32],
            engine.pack.clone(),
            &forged,
            &truth(&engine, graph),
        )
        .is_err()
    );
    let original = HypotheticalPosition::new(engine, 211, native_bindings);
    let rebuilt = HypotheticalPosition::new(root, 212, bindings);
    let answers = original.pending_answers(64).unwrap();
    assert_eq!(rebuilt.pending_answers(64).unwrap(), answers);
    for limit in 0..answers.choices.len() {
        assert_eq!(
            rebuilt.pending_answers(limit).unwrap(),
            original.pending_answers(limit).unwrap(),
            "prefix of {limit} offered answers",
        );
    }
    assert!(answers.choices.iter().any(|answer| matches!(
        &answer.kind, crate::SemanticDecisionKind::Objects { objects, .. } if objects.is_empty()
    )));
    assert!(answers.choices.iter().any(|answer| matches!(
        &answer.kind, crate::SemanticDecisionKind::Objects { objects, .. } if objects.contains(&source)
    )));
    for answer in &answers.choices {
        if let crate::SemanticDecisionKind::Objects { objects, .. } = &answer.kind {
            assert!(objects.is_empty() || objects.contains(&source));
            assert!(
                objects
                    .iter()
                    .all(|handle| choice.candidates.contains(handle))
            );
        }
    }
    let shortfall = crate::SemanticDecisionAnswer {
        player: viewer,
        kind: crate::SemanticDecisionKind::Objects {
            kind: choice.kind,
            objects: vec![
                *choice
                    .candidates
                    .iter()
                    .find(|handle| **handle != source)
                    .unwrap(),
            ],
        },
    };
    assert!(original.fork_after_answer(&shortfall, 100_000).is_err());
    assert!(rebuilt.fork_after_answer(&shortfall, 100_000).is_err());
    for answer in answers.choices {
        let SimulationTransition::Complete {
            position: actual, ..
        } = original.fork_after_answer(&answer, 100_000).unwrap()
        else {
            panic!("native answer")
        };
        let SimulationTransition::Complete {
            position: rebound, ..
        } = rebuilt.fork_after_answer(&answer, 100_000).unwrap()
        else {
            panic!("rebound answer")
        };
        assert_eq!(
            actual.engine.semantic_reference_graph(viewer).unwrap(),
            rebound.engine.semantic_reference_graph(viewer).unwrap()
        );
    }
}
