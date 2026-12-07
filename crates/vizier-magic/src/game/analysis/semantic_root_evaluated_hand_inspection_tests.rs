//! Evaluated opponent discards inspect only the currently authorized hand.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use super::{projected_view, truth};
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::state::ZoneKind;
use crate::{
    AnalysisHandle, CardPack, HypotheticalPosition, MagicCommand, MagicEngine, MagicOutcome,
    ManaPaymentChoice, PuzzleCard, PuzzleSetup, SemanticObjectChoiceOrigin, SemanticReferenceGraph,
    SimulationTransition, ViewerProjection,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const CHOOSER: PlayerId = PlayerId(1);
const SUBJECT: PlayerId = PlayerId(2);

fn scene_with_leng(twin: bool, with_leng: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            CardPack::from_json_lines(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-evaluated-hand-inspection.jsonl"
            )))
            .unwrap()
        })
        .clone();
    let mut rows = vec![
        ("Leshrac's Sigil", CHOOSER, ZoneKind::Battlefield),
        ("Swamp", CHOOSER, ZoneKind::Battlefield),
        ("Swamp", CHOOSER, ZoneKind::Battlefield),
        ("Forest", CHOOSER, ZoneKind::Hand),
        ("Forest", SUBJECT, ZoneKind::Battlefield),
        ("Fog", SUBJECT, ZoneKind::Hand),
        ("Forest", SUBJECT, ZoneKind::Hand),
        ("Island", SUBJECT, ZoneKind::Hand),
        ("Mountain", SUBJECT, ZoneKind::Hand),
    ];
    if with_leng {
        rows.push(("Library of Leng", SUBJECT, ZoneKind::Battlefield));
    }
    for player in [CHOOSER, SUBJECT] {
        let hidden = if player == SUBJECT && twin {
            "Island"
        } else {
            "Forest"
        };
        rows.extend(std::iter::repeat_n((hidden, player, ZoneKind::Library), 6));
    }
    MagicEngine::new_puzzle(
        MatchId([251; 16]),
        [252; 32],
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
    let mut engine = scene_with_leng(twin, with_leng);
    assert!(
        projected_view(&engine, CHOOSER)
            .recipient()
            .graph()
            .visible_other_hands
            .is_empty()
    );
    let mut driver = Driver::new();
    for player in [CHOOSER, SUBJECT] {
        if player == SUBJECT {
            assert!(matches!(
                driver.pass_holder(&mut engine),
                MagicOutcome::Committed(_)
            ));
        }
        for activation in engine.available_mana_abilities(player) {
            driver.commit(
                &mut engine,
                player,
                MagicCommand::ActivateManaAbility { activation },
            );
        }
    }
    let spell = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(SUBJECT)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == engine.card_pack().id_for_name("Fog"))
        .unwrap();
    driver.commit(
        &mut engine,
        SUBJECT,
        MagicCommand::CastSpell { object: spell },
    );
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    let outcome = driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("trigger payment: {outcome:?}");
    };
    assert!(
        projected_view(&engine, CHOOSER)
            .recipient()
            .graph()
            .visible_other_hands
            .is_empty()
    );
    let outcome = driver.submit(
        &mut engine,
        CHOOSER,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
        String::new(),
    );
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
        ),
        "{outcome:?}"
    );
    assert_eq!(
        engine.pending_object_choice_decision().unwrap().authority,
        CHOOSER
    );
    engine.validate_in_flight().unwrap();
    engine
}

fn root(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> (MagicEngine, BTreeMap<AnalysisHandle, ObjectId>) {
    let result = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([253; 16]),
        [254; 32],
        engine.card_pack().clone(),
        graph,
        &truth(engine, graph),
    )
    .expect("evaluated inspection builds a root");
    let (context, _) = Context::semantic_seed(&result.0, &result.1, graph.viewer).unwrap();
    assert_eq!(super::super::export(&result.0, &context).unwrap(), *graph);
    result
}

fn assert_sampled_inspection(view: &crate::PlayerView, engine: &MagicEngine) {
    let graph = view.recipient().graph();
    let decks = engine
        .participating_players()
        .into_iter()
        .map(|owner| {
            let cards = engine
                .state
                .objects()
                .iter()
                .filter_map(|(object, _)| {
                    (engine.owner(object) == Some(owner))
                        .then(|| engine.card_definition(object))
                        .flatten()
                })
                .collect::<Vec<_>>();
            (owner, cards)
        })
        .collect::<BTreeMap<_, _>>();
    for seed in [[253; 32], [254; 32]] {
        let hypothesis = crate::sample_root_hypothesis(
            engine.card_pack(),
            graph,
            view.recipient().knowledge(),
            view.recipient().rights(),
            &decks,
            seed,
        )
        .unwrap();
        assert_eq!(&hypothesis.rights, view.recipient().rights());
        let (sample, bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([253; 16]),
            seed,
            engine.card_pack().clone(),
            graph,
            &hypothesis,
        )
        .unwrap();
        let (context, _) = Context::semantic_seed(&sample, &bindings, graph.viewer).unwrap();
        assert_eq!(super::super::export(&sample, &context).unwrap(), *graph);
    }
}

#[test]
fn opponent_discard_placement_rederives_the_distinct_discard_chooser() {
    let mut engine = pending_with_leng(false, true);
    let pending = engine.pending_object_choice_decision().unwrap();
    let mut driver = Driver::new();
    driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        CHOOSER,
        pending.choose(pending.candidates[0]).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedDiscardPlacement(placement) = outcome else {
        panic!("opponent's discard replacement: {outcome:?}");
    };
    assert_eq!(placement.player, SUBJECT);
    let observer = projected_view(&engine, CHOOSER);
    assert_eq!(observer.recipient().graph().visible_other_hands.len(), 3);
    assert!(
        observer
            .recipient()
            .graph()
            .pending_discard_placement
            .is_none()
    );
    driver.checkpoint(&engine);
    let view = projected_view(&engine, SUBJECT);
    let graph = view.recipient().graph();
    assert_eq!(
        graph.pending_discard_placement.as_ref().unwrap().origin,
        crate::SemanticDiscardPlacementOrigin::EvaluatedDiscard
    );
    let (rebuilt, _) = root(&engine, graph);
    for top in [false, true] {
        let mut finished = Vec::new();
        for mut checked in [engine.clone(), rebuilt.clone()] {
            let pending = checked.pending_discard_placement_decision().unwrap();
            let cards = if top {
                pending.cards.clone()
            } else {
                Vec::new()
            };
            let mut driver = Driver::new();
            driver.next_command = checked.in_flight.as_ref().unwrap().meta.command_id.0;
            driver.checkpoint(&checked);
            driver.commit(&mut checked, SUBJECT, pending.choose(cards).unwrap());
            assert!(checked.in_flight.is_none());
            assert_eq!(
                checked
                    .objects_in(checked.location(ZoneKind::Hand, Some(SUBJECT)))
                    .len(),
                2
            );
            assert_eq!(
                checked
                    .objects_in(checked.location(ZoneKind::Graveyard, Some(SUBJECT)))
                    .len(),
                usize::from(!top)
            );
            assert_eq!(
                checked
                    .objects_in(checked.location(ZoneKind::Library, Some(SUBJECT)))
                    .len(),
                6 + usize::from(top)
            );
            finished.push(checked.semantic_reference_graph(SUBJECT).unwrap());
        }
        assert_eq!(finished[0], finished[1]);
    }
    let mut forged = graph.clone();
    forged
        .pending_discard_placement
        .as_mut()
        .unwrap()
        .decision_player = CHOOSER;
    assert!(
        MagicEngine::from_semantic_graph(
            MatchId([253; 16]),
            [254; 32],
            engine.card_pack().clone(),
            &forged,
            &truth(&engine, graph)
        )
        .is_err()
    );
}

fn answered_checkpoint(
    mut engine: MagicEngine,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    answer: &crate::SemanticDecisionAnswer,
) -> MagicEngine {
    let mut driver = Driver::new();
    driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
    driver.checkpoint(&engine);
    let context = Context::from_engine(&engine, bindings, CHOOSER).unwrap();
    let command = crate::game::analysis::semantic_choices::command(&context, answer).unwrap();
    driver.commit(&mut engine, CHOOSER, command);
    assert!(engine.in_flight.is_none());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(SUBJECT)))
            .len(),
        2
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(SUBJECT)))
            .len(),
        1
    );
    let view = projected_view(&engine, CHOOSER);
    assert_eq!(view.recipient().graph().visible_other_hands.len(), 2);
    assert_eq!(
        engine.recipient_hidden_rights(CHOOSER).unwrap()[&SUBJECT]
            .hand_members
            .values()
            .sum::<u32>(),
        2
    );
    engine
}

#[test]
fn evaluated_opponent_hand_inspection_preserves_every_answer_and_checkpoint_future() {
    let engine = pending(false);
    let mut projection = ViewerProjection::for_player_view(CHOOSER, 7);
    let view =
        super::try_projected_view_with_projection(&engine, CHOOSER, &mut projection).unwrap();
    let graph = view.recipient().graph();
    assert_eq!(graph.visible_other_hands.len(), 3);
    let choice = graph.pending_object_choice.as_ref().unwrap();
    assert_eq!(choice.origin, SemanticObjectChoiceOrigin::EvaluatedDiscard);
    assert_eq!(choice.decision_player, CHOOSER);
    assert_eq!(choice.candidates.len(), 3);
    let native_bindings = engine
        .state
        .objects()
        .iter()
        .filter_map(|(object, _)| {
            projection
                .issued_handle(object)
                .map(|handle| (AnalysisHandle(handle), object))
        })
        .collect::<BTreeMap<_, _>>();
    let (root_engine, root_bindings) = root(&engine, graph);
    let native = HypotheticalPosition::new(engine.clone(), 7, native_bindings.clone());
    let rebuilt = HypotheticalPosition::new(root_engine.clone(), 9, root_bindings.clone());
    let answers = native.pending_answers(16).unwrap();
    assert!(answers.complete);
    assert_eq!(answers.choices.len(), 3);
    assert_eq!(rebuilt.pending_answers(16).unwrap(), answers);
    for answer in &answers.choices {
        let SimulationTransition::Complete {
            position: first, ..
        } = native.fork_after_answer(answer, 100_000).unwrap()
        else {
            panic!("native answer");
        };
        let SimulationTransition::Complete {
            position: second, ..
        } = rebuilt.fork_after_answer(answer, 100_000).unwrap()
        else {
            panic!("root answer");
        };
        assert_eq!(
            first.engine.semantic_reference_graph(CHOOSER).unwrap(),
            second.engine.semantic_reference_graph(CHOOSER).unwrap()
        );
        let first = answered_checkpoint(engine.clone(), &native_bindings, answer);
        let second = answered_checkpoint(root_engine.clone(), &root_bindings, answer);
        assert_eq!(
            first.semantic_reference_graph(CHOOSER).unwrap(),
            second.semantic_reference_graph(CHOOSER).unwrap()
        );
    }
}

#[test]
fn evaluated_hand_inspection_keeps_libraries_and_unrelated_hands_private() {
    let first = pending(false);
    let second = pending(true);
    let a = projected_view(&first, CHOOSER);
    let b = projected_view(&second, CHOOSER);
    assert_eq!(a.recipient().graph(), b.recipient().graph());
    assert!(a.recipient().graph().visible_library.is_empty());
    let mut inspected = BTreeMap::new();
    for card in &a.recipient().graph().visible_other_hands {
        assert_eq!(card.owner, SUBJECT);
        *inspected.entry(card.definition).or_insert(0) += 1;
    }
    assert_eq!(a.recipient().rights()[&SUBJECT].hand_members, inspected);
    assert_sampled_inspection(&a, &first);
    let other = projected_view(&first, SUBJECT);
    assert!(other.recipient().graph().pending_object_choice.is_none());
    assert!(other.view().object_choice.is_none());
    assert!(other.recipient().graph().visible_other_hands.is_empty());
    let mut invalid = first.clone();
    invalid.in_flight.as_mut().unwrap().decision_player = SUBJECT;
    invalid.in_flight.as_mut().unwrap().refresh_hash();
    assert!(
        crate::game::resolution_evaluation::evaluated_hand_inspection(&invalid, SUBJECT).is_none()
    );
}

#[test]
fn evaluated_hand_inspection_rejects_forged_rows_domains_and_authority() {
    let engine = pending(false);
    let view = projected_view(&engine, CHOOSER);
    let graph = view.recipient().graph();
    let mut mutations = Vec::new();
    let mut missing = graph.clone();
    missing.visible_other_hands.remove(0);
    mutations.push(missing);
    let mut owner = graph.clone();
    owner.visible_other_hands[0].owner = CHOOSER;
    mutations.push(owner);
    let mut partial = graph.clone();
    partial
        .pending_object_choice
        .as_mut()
        .unwrap()
        .candidates
        .pop();
    mutations.push(partial);
    let mut authority = graph.clone();
    authority
        .pending_object_choice
        .as_mut()
        .unwrap()
        .decision_player = SUBJECT;
    mutations.push(authority);
    let mut origin = graph.clone();
    origin.pending_object_choice.as_mut().unwrap().origin = SemanticObjectChoiceOrigin::Direct;
    mutations.push(origin);
    let mut alien = graph.clone();
    alien.pending_object_choice.as_mut().unwrap().candidates[0] = graph.recipient_hand[0].handle;
    mutations.push(alien);
    for forged in mutations {
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([253; 16]),
                [254; 32],
                engine.card_pack().clone(),
                &forged,
                &truth(&engine, graph)
            )
            .is_err(),
            "unproved hand/authority/domain rejects"
        );
    }
}
