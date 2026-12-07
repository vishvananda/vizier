//! Search membership survives independent roots without leaking positions.
use super::library_inspection::{answer, assert_parity, graph_and_bindings, independent};
use super::{projected_view, truth};
use crate::game::test_support::Driver;
use crate::state::{ModeId, ObjectRole, ZoneKind};
use crate::{
    CardPack, HypotheticalPosition, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup,
};
use vizier_core::{MatchId, PlayerId};

#[test]
fn basic_land_selection_rebuilds_before_move_and_shuffle() {
    use crate::game::resolution_object_choice::tests::exercise_basic_land_selection;
    use crate::{SemanticDecisionAnswer, SemanticDecisionKind, SimulationTransition};

    for tapped in [false, true] {
        exercise_basic_land_selection(tapped, |engine| {
            let (graph, bindings) = graph_and_bindings(engine);
            let choice = graph
                .pending_object_choice
                .as_ref()
                .expect("library selection");
            assert_eq!(choice.inspected.len(), 2);
            assert!(graph.visible_library.is_empty());
            let native = HypotheticalPosition::new(engine.clone(), 1, bindings);
            let rebuilt = independent(engine, &graph);
            let answers = native.pending_answers(8).unwrap();
            assert_eq!(answers, rebuilt.pending_answers(8).unwrap());
            for kind in [SemanticDecisionKind::CancelObject].into_iter().chain(
                choice
                    .candidates
                    .iter()
                    .copied()
                    .map(SemanticDecisionKind::Object),
            ) {
                let answer = SemanticDecisionAnswer {
                    player: graph.viewer,
                    kind,
                };
                let SimulationTransition::Complete {
                    position: actual, ..
                } = native.fork_after_answer(&answer, 1024).unwrap()
                else {
                    panic!("native search answer did not finish the resolution");
                };
                let SimulationTransition::Complete {
                    position: restored, ..
                } = rebuilt.fork_after_answer(&answer, 1024).unwrap()
                else {
                    panic!("recipient search answer did not finish the resolution");
                };
                assert_parity(&actual, &restored);
            }
        });
    }
}

fn pending(token_first: bool, hidden_twin: bool) -> MagicEngine {
    let modes = if token_first {
        "• Create a 1/1 white Human creature token.\\n• Search your library for a basic land card, put it onto the battlefield tapped, then shuffle."
    } else {
        "• Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.\\n• Create a 1/1 white Human creature token."
    };
    let source = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000007bd1","name":"Generic Modal Search","layout":"normal","mana_cost":"{{0}}","type_line":"Sorcery","oracle_text":"Choose two —\n{modes}\n• Create a Food token."}}
{{"oracle_id":"00000000-0000-4000-8000-000000007bd2","name":"Generic Basic","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}
{{"oracle_id":"00000000-0000-4000-8000-000000007bd3","name":"Generic Hidden Land","layout":"normal","type_line":"Land","oracle_text":"{{T}}: Add {{C}}."}}
{{"oracle_id":"00000000-0000-4000-8000-000000007bd4","name":"Generic Hidden Artifact","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact","oracle_text":"{{T}}: Add {{C}}."}}"#
    );
    let pack = CardPack::from_json_lines(&source).expect("generic modal pack");
    let hidden = if hidden_twin {
        "Generic Hidden Artifact"
    } else {
        "Generic Hidden Land"
    };
    let cards = [
        ("Generic Modal Search", PlayerId(1), ZoneKind::Hand),
        ("Generic Basic", PlayerId(1), ZoneKind::Library),
        (hidden, PlayerId(1), ZoneKind::Library),
        ("Generic Basic", PlayerId(1), ZoneKind::Library),
        (hidden, PlayerId(2), ZoneKind::Library),
        (hidden, PlayerId(2), ZoneKind::Hand),
    ]
    .map(|(name, owner, zone)| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([241; 16]),
        [242; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut driver = Driver::new();
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("modal cast");
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        modes.choose_modes(vec![ModeId(2), ModeId(1)]).unwrap(),
    );
    driver.pass_holder(&mut engine);
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    let restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    engine
}

#[test]
fn modal_basic_search_roots_preserve_membership_decline_and_mode_order() {
    for token_first in [false, true] {
        let engine = pending(token_first, false);
        let twin = pending(token_first, true);
        let (graph, bindings) = graph_and_bindings(&engine);
        assert_eq!(
            graph,
            graph_and_bindings(&twin).0,
            "uninspected cards stay private"
        );
        let choice = graph.pending_object_group.as_ref().unwrap();
        assert_eq!((choice.minimum, choice.maximum), (0, 1));
        assert_eq!(choice.inspected.len(), 2);
        assert_eq!(choice.candidates.len(), 2);
        assert!(
            graph.visible_library.is_empty(),
            "membership grants no position"
        );
        assert!(
            projected_view(&engine, PlayerId(2))
                .recipient()
                .graph()
                .pending_object_group
                .is_none()
        );
        let opponent = projected_view(&engine, PlayerId(2));
        assert!(opponent.recipient().graph().visible_library.is_empty());
        let native = HypotheticalPosition::new(engine.clone(), 1, bindings);
        let root = independent(&engine, &graph);
        assert_eq!(
            native.pending_answers(64).unwrap(),
            root.pending_answers(64).unwrap()
        );
        for selected in [
            vec![],
            vec![choice.candidates[0]],
            vec![choice.candidates[1]],
        ] {
            let landed = !selected.is_empty();
            let actual = answer(&native, &graph, selected.clone());
            let rebuilt = answer(&root, &graph, selected);
            assert_parity(&actual, &rebuilt);
            let battlefield = rebuilt
                .engine
                .objects_in(rebuilt.engine.location(ZoneKind::Battlefield, None));
            assert_eq!(
                battlefield.len(),
                1 + usize::from(landed),
                "earlier token never repeats"
            );
            let basic = rebuilt
                .engine
                .card_pack()
                .id_for_name("Generic Basic")
                .unwrap();
            for object in battlefield {
                if rebuilt.engine.card_definition(*object) == Some(basic) {
                    let ObjectRole::Permanent(permanent) =
                        &rebuilt.engine.state.objects().get(*object).unwrap().role
                    else {
                        panic!("land");
                    };
                    assert!(permanent.tapped);
                }
            }
            assert!(rebuilt.engine.stack_objects().is_empty());
            assert!(
                rebuilt
                    .engine
                    .semantic_reference_graph(PlayerId(1))
                    .unwrap()
                    .visible_library
                    .is_empty()
            );
        }
    }
}

#[test]
fn modal_basic_search_roots_reject_forged_membership_and_choice_contract() {
    let engine = pending(false, false);
    let graph = graph_and_bindings(&engine).0;
    for mutation in 0..6 {
        let mut forged = graph.clone();
        let choice = forged.pending_object_group.as_mut().unwrap();
        match mutation {
            0 => choice.inspected[0].owner = PlayerId(2),
            1 => {
                choice.inspected[0].definition = engine
                    .card_pack()
                    .id_for_name("Generic Hidden Land")
                    .unwrap();
            }
            2 => choice.inspected.pop().map(|_| ()).unwrap(),
            3 => choice.maximum = 2,
            4 => choice.minimum = 1,
            5 => choice.candidates.reverse(),
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph_with_bindings(
                MatchId([243; 16]),
                [244; 32],
                engine.card_pack().clone(),
                &forged,
                &truth(&engine, &graph)
            )
            .is_err(),
            "mutation {mutation}"
        );
    }
}
