//! Different answers within one printed time-travel instruction.
use super::*;
use crate::knight::root_with_graph;
use vizier_magic_wire::{SemanticObjectReference, SemanticValueChoiceSubject};

fn counters(game: &MagicEngine) -> [i64; 4] {
    [
        counter(game, A, FIRE),
        counter(game, A, SUSPENDED),
        counter(game, B, FIRE),
        counter(game, B, SUSPENDED),
    ]
}

fn pending_contract(game: &MagicEngine, prefix: &[bool]) {
    let graph = game.semantic_reference_graph(A).unwrap();
    let control = graph.decision_control.expect("decision authority");
    assert_eq!(control.subject, A);
    assert_eq!(control.authority, A);
    let choice = graph
        .pending_value_choice
        .as_ref()
        .expect("chooser continuation");
    assert_eq!(choice.decision_player, A);
    assert_eq!(choice.candidates.len(), 2);
    assert!(choice.candidates.contains(&DecisionValue::Bool(false)));
    assert!(choice.candidates.contains(&DecisionValue::Bool(true)));
    let progress = choice.time_travel.as_ref().expect("time travel prefix");
    assert_eq!(progress.repetition, 0);
    assert_eq!(progress.prior, prefix);

    let SemanticValueChoiceSubject::Ability(subject) = choice.subject else {
        panic!("the printed combat trigger is an ability");
    };
    let ability = graph
        .stack
        .iter()
        .find(|row| row.object == subject)
        .unwrap();
    let beetle = graph
        .battlefield
        .iter()
        .find(|row| row.representation.card_definition() == game.card_pack().id_for_oracle(BEETLE))
        .unwrap();
    assert_eq!(
        ability.references.source,
        Some(SemanticObjectReference::Present(beetle.handle))
    );
    assert!(ability.references.triggered.is_some());
    assert!(
        ability.references.target_groups.is_empty(),
        "time travel does not target"
    );

    let other = game.semantic_reference_graph(B).unwrap();
    assert_eq!(other.decision_control, graph.decision_control);
    assert!(other.pending && other.pending_value_choice.is_none());
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "time-beetle", "time travel prefix");
    }
    assert!(matches!(
        root_with_graph(game, A, |forged| {
            let choice = forged.pending_value_choice.as_mut().unwrap();
            choice.subject = SemanticValueChoiceSubject::Spell(subject);
        }),
        Err(SimulationError::InvalidObservation)
    ));
}

#[test]
fn printed_time_beetle_mixed_choices_and_prefix_roots() {
    let (game, _) = full_fixture();
    let (twin, _) = full_fixture_with_hidden(ISLAND);
    assert_eq!(
        game.semantic_reference_graph(A).unwrap(),
        twin.semantic_reference_graph(A).unwrap()
    );
    let before = counters(&game);
    assert_eq!(before, [1, 3, 1, 4]);
    // The verified program visits the battlefield first, then exile. Each
    // object offers decline or (accept, add/remove); proposals commit together.
    let cases: &[(&[bool], [i64; 4])] = &[
        (&[true, true, true, false], [2, 2, 1, 4]),
        (&[true, false, true, true], [0, 4, 1, 4]),
        (&[false, true, true], [1, 4, 1, 4]),
        (&[true, false, false], [0, 3, 1, 4]),
        (&[false, false], [1, 3, 1, 4]),
    ];
    for viewer in [A, B] {
        for &(answers, expected) in cases {
            let mut native = game.clone();
            let mut hidden_twin = twin.clone();
            let mut branch = root(&game, viewer).expect("public independent root");
            let mut native_id = 2200;
            let mut branch_id = 2300;
            let mut twin_id = 2400;
            unblocked_to_choice(&mut native, &mut native_id);
            unblocked_to_choice(&mut hidden_twin, &mut twin_id);
            unblocked_to_choice(&mut branch, &mut branch_id);
            assert_eq!(branch.state().root_instance().players[&B].life.get(), 19);
            let mut resumed = Vec::new();
            for (index, &answer) in answers.iter().enumerate() {
                assert_eq!(
                    counters(&branch),
                    before,
                    "simultaneous batch is uncommitted"
                );
                pending_contract(&branch, &answers[..index]);
                assert_eq!(
                    native.semantic_reference_graph(A).unwrap(),
                    hidden_twin.semantic_reference_graph(A).unwrap(),
                    "hidden hand through the same legal prefix"
                );
                let mut restored = root(&branch, A).expect("chooser prefix root");
                for &remaining in &answers[index..] {
                    assert!(matches!(
                        choose(&mut restored, remaining),
                        MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
                    ));
                }
                assert!(restored.pending_value_decision().is_none());
                assert_eq!(counters(&restored), expected);
                resumed.push(restored);
                for engine in [&mut native, &mut branch, &mut hidden_twin] {
                    assert!(matches!(
                        choose(engine, answer),
                        MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
                    ));
                }
            }
            assert!(branch.pending_value_decision().is_none());
            assert!(native.pending_value_decision().is_none());
            assert_eq!(counters(&branch), expected);
            assert_eq!(counters(&native), expected);
            assert_eq!(
                native.semantic_reference_graph(A).unwrap(),
                hidden_twin.semantic_reference_graph(A).unwrap()
            );
            assert_eq!(
                branch.semantic_reference_graph(viewer).unwrap(),
                native.semantic_reference_graph(viewer).unwrap()
            );
            for restored in resumed {
                assert_eq!(
                    restored.semantic_reference_graph(A).unwrap(),
                    branch.semantic_reference_graph(A).unwrap()
                );
            }
        }
    }
}
