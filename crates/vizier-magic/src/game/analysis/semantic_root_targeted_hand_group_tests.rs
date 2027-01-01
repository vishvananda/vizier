//! Active hand inspection permits grouped choices without disclosing libraries.
use std::collections::BTreeMap;
use std::sync::OnceLock;

use super::{projected_view, truth, try_projected_view};
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::state::ZoneKind;
use crate::{
    AnalysisHandle, CardPack, HypotheticalPosition, MagicCommand, MagicEngine, MagicOutcome,
    ManaPaymentChoice, PuzzleCard, PuzzleSetup, SemanticDecisionKind, SimulationTransition, Target,
    ViewerProjection,
};
use vizier_core::{MatchId, PlayerId};

fn scene(twin: bool, with_leng: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-targeted-hand-group.jsonl"
            ))
            .unwrap();
            CardPack::from_json_lines(&source).unwrap()
        })
        .clone();
    let mut rows = vec![("Mind Warp", PlayerId(1), ZoneKind::Hand)];
    rows.extend(["Forest", "Island", "Mountain"].map(|name| (name, PlayerId(2), ZoneKind::Hand)));
    rows.extend(std::iter::repeat_n(
        ("Swamp", PlayerId(1), ZoneKind::Battlefield),
        2,
    ));
    rows.extend(std::iter::repeat_n(
        ("Forest", PlayerId(1), ZoneKind::Battlefield),
        4,
    ));
    if with_leng {
        rows.push(("Library of Leng", PlayerId(2), ZoneKind::Battlefield));
    }
    for player in [PlayerId(1), PlayerId(2)] {
        let hidden = if player == PlayerId(2) && twin {
            "Plains"
        } else {
            "Forest"
        };
        rows.extend(std::iter::repeat_n((hidden, player, ZoneKind::Library), 6));
    }
    MagicEngine::new_puzzle(
        MatchId([245; 16]),
        [246; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: rows
                .into_iter()
                .map(|(name, owner, zone)| PuzzleCard {
                    definition: pack.id_for_name(name).unwrap(),
                    owner,
                    zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap()
}

fn pending(twin: bool) -> MagicEngine {
    pending_with_leng(twin, false)
}

fn pending_with_leng(twin: bool, with_leng: bool) -> MagicEngine {
    let mut engine = scene(twin, with_leng);
    assert!(
        projected_view(&engine, PlayerId(1))
            .recipient()
            .graph()
            .visible_other_hands
            .is_empty()
    );
    let mut driver = Driver::new();
    for activation in engine.available_mana_abilities(PlayerId(1)) {
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object },
        String::new(),
    );
    for _ in 0..4 {
        let command = match outcome {
            MagicOutcome::SuspendedVariables(choice) => choice.choose_x(2.into()).unwrap(),
            MagicOutcome::Suspended(choice) => {
                choice.choose_single(Target::Player(PlayerId(2))).unwrap()
            }
            MagicOutcome::SuspendedPayment(choice) => MagicCommand::ChoosePayment {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
            MagicOutcome::Committed(_) => {
                driver.next_command += 1;
                assert!(matches!(
                    driver.pass_holder(&mut engine),
                    MagicOutcome::Committed(_)
                ));
                assert!(matches!(
                    driver.pass_holder(&mut engine),
                    MagicOutcome::SuspendedObjectGroup(_)
                ));
                engine.validate_in_flight().expect("native hand cursor");
                driver.checkpoint(&engine);
                return engine;
            }
            ref other @ (MagicOutcome::SuspendedValueChoice(_)
            | MagicOutcome::Rejected(_)
            | MagicOutcome::SuspendedModes(_)
            | MagicOutcome::SuspendedObjectChoice(_)
            | MagicOutcome::SuspendedTapState(_)
            | MagicOutcome::SuspendedBasicLandType(_)
            | MagicOutcome::SuspendedTextWord(_)
            | MagicOutcome::SuspendedManaAbility(_)
            | MagicOutcome::SuspendedDamageOrder(_)
            | MagicOutcome::SuspendedReplacement(_)
            | MagicOutcome::SuspendedObjectGroup(_)
            | MagicOutcome::SuspendedProliferate(_)
            | MagicOutcome::SuspendedVenture(_)
            | MagicOutcome::SuspendedComponent(_)
            | MagicOutcome::SuspendedDiscardPlacement(_)
            | MagicOutcome::DecisionAborted
            | MagicOutcome::WorkYield(_)
            | MagicOutcome::Faulted(_)) => panic!("Mind Warp announcement: {other:?}"),
        };
        outcome = driver.submit(&mut engine, PlayerId(1), command, String::new());
    }
    panic!("Mind Warp announcement did not finish");
}

#[test]
fn targeted_hand_discard_replacement_survives_native_checkpoint() {
    let mut engine = pending_with_leng(false, true);
    let choice = engine.pending_object_group_decision().unwrap();
    let mut driver = Driver::new();
    driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        choice.choose(choice.candidates[..2].to_vec()).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedDiscardPlacement(placement) = outcome else {
        panic!("targeted discard placement: {outcome:?}");
    };
    assert_eq!(placement.player, PlayerId(2));
    assert_eq!(placement.cards.len(), 2);
    engine
        .validate_in_flight()
        .expect("native placement cursor");
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(2),
        placement.choose(vec![placement.cards[0]]).unwrap(),
    );
    assert!(engine.in_flight.is_none());
    for (zone, count) in [
        (ZoneKind::Hand, 1),
        (ZoneKind::Graveyard, 1),
        (ZoneKind::Library, 7),
    ] {
        assert_eq!(
            engine
                .objects_in(engine.location(zone, Some(PlayerId(2))))
                .len(),
            count
        );
    }
    driver.checkpoint(&engine);
}

fn root(
    engine: &MagicEngine,
) -> (
    MagicEngine,
    BTreeMap<crate::AnalysisHandle, vizier_core::ObjectId>,
) {
    let player = projected_view(engine, PlayerId(1));
    let graph = player.recipient().graph();
    let result = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([247; 16]),
        [248; 32],
        engine.card_pack().clone(),
        graph,
        &truth(engine, graph),
    )
    .expect("permitted opponent hand builds a root");
    let (context, _) = Context::semantic_seed(&result.0, &result.1, PlayerId(1)).unwrap();
    assert_eq!(super::super::export(&result.0, &context).unwrap(), *graph);
    result
}

#[test]
fn permitted_opponent_hand_group_preserves_all_answers_and_checkpoint_futures() {
    let mut graphs = Vec::new();
    for twin in [false, true] {
        let engine = pending(twin);
        let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
        let player =
            super::try_projected_view_with_projection(&engine, PlayerId(1), &mut projection)
                .unwrap();
        let native_bindings: BTreeMap<_, _> = engine
            .state
            .objects()
            .iter()
            .filter_map(|(object, _)| {
                projection
                    .issued_handle(object)
                    .map(|handle| (AnalysisHandle(handle), object))
            })
            .collect();
        let graph = player.recipient().graph();
        assert_eq!(graph.visible_other_hands.len(), 3);
        let choice = graph.pending_object_group.as_ref().unwrap();
        assert_eq!((choice.minimum, choice.maximum), (2, 2));
        assert!(choice.candidates.iter().all(|handle| {
            graph
                .visible_other_hands
                .iter()
                .any(|row| row.handle == *handle && row.owner == PlayerId(2))
        }));
        assert!(graph.visible_library.is_empty());
        graphs.push(graph.clone());
        let (rebuilt, bindings) = root(&engine);
        let original = HypotheticalPosition::new(engine.clone(), 245, native_bindings.clone());
        let rebuilt = HypotheticalPosition::new(rebuilt, 247, bindings);
        let answers = original.pending_answers(64).unwrap();
        assert_eq!(rebuilt.pending_answers(64).unwrap(), answers);
        assert!(answers.complete);
        assert_eq!(answers.choices.len(), 3);
        for answer in &answers.choices {
            let SemanticDecisionKind::Objects { objects, .. } = &answer.kind else {
                panic!("group answer");
            };
            assert_eq!(objects.len(), 2);
            let SimulationTransition::Complete {
                position: native, ..
            } = original.fork_after_answer(answer, 100_000).unwrap()
            else {
                panic!("native answer");
            };
            let SimulationTransition::Complete {
                position: sampled, ..
            } = rebuilt.fork_after_answer(answer, 100_000).unwrap()
            else {
                panic!("root answer");
            };
            assert_eq!(
                native.engine.semantic_reference_graph(PlayerId(1)).unwrap(),
                sampled
                    .engine
                    .semantic_reference_graph(PlayerId(1))
                    .unwrap()
            );
            for (mut checked, bindings) in
                [(engine.clone(), native_bindings.clone()), root(&engine)]
            {
                let cursor = checked.in_flight.as_ref().unwrap();
                let context = Context::from_engine(&checked, &bindings, PlayerId(1)).unwrap();
                let command =
                    crate::game::analysis::semantic_choices::command(&context, answer).unwrap();
                let mut driver = Driver::new();
                driver.next_command = cursor.meta.command_id.0;
                driver.checkpoint(&checked);
                driver.commit(&mut checked, PlayerId(1), command);
                assert!(checked.in_flight.is_none());
                assert_eq!(
                    checked
                        .objects_in(checked.location(ZoneKind::Hand, Some(PlayerId(2))))
                        .len(),
                    1
                );
                assert_eq!(
                    checked
                        .objects_in(checked.location(ZoneKind::Graveyard, Some(PlayerId(2))))
                        .len(),
                    2
                );
            }
        }
    }
    assert_eq!(graphs[0], graphs[1], "undisclosed libraries stay hidden");
}

#[test]
fn opponent_hand_groups_refuse_unrepresented_cards_and_forged_domains() {
    let engine = pending(false);
    let player = projected_view(&engine, PlayerId(1));
    let graph = player.recipient().graph();
    let opponent = try_projected_view(&engine, PlayerId(2)).unwrap();
    assert!(opponent.recipient().graph().pending_object_group.is_none());
    let mut mutations = Vec::new();
    let mut removed = graph.clone();
    removed.visible_other_hands.remove(0);
    mutations.push(removed);
    let mut wrong_owner = graph.clone();
    wrong_owner.visible_other_hands[0].owner = PlayerId(1);
    mutations.push(wrong_owner);
    let mut wrong_bound = graph.clone();
    wrong_bound.pending_object_group.as_mut().unwrap().minimum = 1;
    mutations.push(wrong_bound);
    let mut wrong_kind = graph.clone();
    wrong_kind.pending_object_group.as_mut().unwrap().kind =
        crate::ObjectGroupChoiceKind::PutPermanentFromHand;
    mutations.push(wrong_kind);
    for forged in mutations {
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([247; 16]),
                [248; 32],
                engine.card_pack().clone(),
                &forged,
                &truth(&engine, graph),
            )
            .is_err(),
            "invented hand or selection permission rejects"
        );
    }
}
