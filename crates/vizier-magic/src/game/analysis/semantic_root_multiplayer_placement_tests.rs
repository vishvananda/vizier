//! Buffered foreign topdeck orders are hypotheses even with a revealed hand.
use super::fixture::{choose, hypothesis, placements, root, submit};
use super::projected_view;
use crate::{
    MagicCommand, MagicEngine, MagicOutcome, SemanticConcealedDiscardPlacement, SimulationError,
};
use vizier_core::PlayerId;

fn place(engine: &mut MagicEngine, order: usize) {
    let choice = engine.pending_discard_placement_decision().unwrap();
    let library_top = match order {
        0 => vec![],
        1 => choice.cards.clone(),
        2 => choice.cards.iter().copied().rev().collect(),
        _ => panic!("fixture order"),
    };
    let outcome = submit(
        engine,
        choice.player,
        MagicCommand::ChooseDiscardPlacement {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            library_top,
        },
    );
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedObjectGroup(_)
                | MagicOutcome::SuspendedDiscardPlacement(_)
        ),
        "{outcome:?}"
    );
}

#[test]
fn foreign_placement_orders_stay_private_with_revealed_and_unrevealed_hands() {
    for revealed in [false, true] {
        let mut expected = None;
        for order in 0..3 {
            let mut engine = placements("Mind Bomb", &[PlayerId(1), PlayerId(2)], revealed);
            choose(&mut engine, &[0, 1]);
            choose(&mut engine, &[0, 1]);
            place(&mut engine, order);
            let view = projected_view(&engine, PlayerId(2));
            let graph = view.recipient().graph();
            assert!(
                graph
                    .pending_discard_placement
                    .as_ref()
                    .unwrap()
                    .prior_placements
                    .is_empty()
            );
            if let Some(expected) = &expected {
                assert_eq!(&view, expected);
            } else {
                expected = Some(view.clone());
            }
            let truth = hypothesis(&engine, graph);
            assert_eq!(truth.concealed_discard_placements.len(), 1);
            root(&engine, graph, &truth).expect("private order is an explicit root hypothesis");
            let mut missing = truth.clone();
            missing.concealed_discard_placements.clear();
            assert!(matches!(
                root(&engine, graph, &missing),
                Err(SimulationError::IncompleteKnowledge)
            ));
            for seed in [[71; 32], [72; 32]] {
                missing.concealed_group_seed = Some(seed);
                let first = root(&engine, graph, &missing).unwrap();
                let second = root(&engine, graph, &missing).unwrap();
                assert_eq!(
                    first.0.serialization_record(),
                    second.0.serialization_record()
                );
            }
            for guess in [
                SemanticConcealedDiscardPlacement {
                    player: PlayerId(2),
                    library_top_slots: vec![],
                },
                SemanticConcealedDiscardPlacement {
                    player: PlayerId(1),
                    library_top_slots: vec![99],
                },
                SemanticConcealedDiscardPlacement {
                    player: PlayerId(1),
                    library_top_slots: vec![0, 0],
                },
                SemanticConcealedDiscardPlacement {
                    player: PlayerId(1),
                    library_top_slots: vec![2],
                },
            ] {
                let mut forged = truth.clone();
                forged.concealed_discard_placements.insert(0, guess);
                assert!(matches!(
                    root(&engine, graph, &forged),
                    Err(SimulationError::InvalidHypothesis)
                ));
            }
        }
    }
}

#[test]
fn later_public_groups_rebuild_from_committed_discard_placements() {
    let mut engine = placements("Pox", &[PlayerId(1), PlayerId(2)], false);
    choose(&mut engine, &[0]);
    choose(&mut engine, &[0]);
    let selected = engine.pending_discard_placement_decision().unwrap().cards[0];
    let lineage = engine
        .state
        .objects()
        .get(selected)
        .unwrap()
        .provenance
        .lineage;
    place(&mut engine, 1);
    place(&mut engine, 0);
    let library = engine.location(crate::state::ZoneKind::Library, Some(PlayerId(1)));
    let top = *engine.objects_in(library).last().unwrap();
    assert_eq!(
        engine.state.objects().get(top).unwrap().provenance.lineage,
        lineage
    );
    let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
    let group = graph.pending_object_group.as_ref().unwrap();
    assert!(group.prior.is_empty());
    assert!(group.prior_placements.is_empty());
    let truth = hypothesis(&engine, &graph);
    root(&engine, &graph, &truth).expect("intermediate sacrifice after both placements");
    let mut forged = truth;
    forged.concealed_discard_placements.insert(
        0,
        SemanticConcealedDiscardPlacement {
            player: PlayerId(2),
            library_top_slots: vec![],
        },
    );
    assert!(matches!(
        root(&engine, &graph, &forged),
        Err(SimulationError::InvalidHypothesis)
    ));
}
