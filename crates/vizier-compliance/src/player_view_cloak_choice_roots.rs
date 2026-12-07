//! Public subset progress and private inspection reconstruct from recipient facts.
use super::{fixture, rebuild, root, submit, truth};
use vizier_core::PlayerId;
use vizier_magic::{MagicCommand, MagicOutcome};
pub(crate) fn assert_pending_roots() {
    for source in [
        include_str!("../../../compliance/cases/foundation/05-effects/cloak-recloak-both.mtg"),
        crate::player_view_cloak_tests::STANDALONE_RECLOAK,
    ] {
        let mut engine = fixture(source, 3);
        let stages = engine
            .pending_object_choice_decision()
            .unwrap()
            .candidates
            .len();
        for stage in 0..stages {
            assert!(engine.pending_object_choice_decision().is_some());
            for viewer in engine.players() {
                let mut rebuilt = root(&engine, viewer);
                let mut native = engine.clone();
                for current in [&mut native, &mut rebuilt] {
                    let pending = current.pending_object_choice_decision().unwrap();
                    let outcome = submit(
                        current,
                        PlayerId(1),
                        MagicCommand::DecisionCancellation {
                            decision_id: pending.id,
                            decision_revision: pending.expected_revision,
                        },
                        1770,
                    );
                    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
                }
                for player in engine.players() {
                    assert_eq!(
                        native.semantic_reference_graph(player).unwrap(),
                        rebuilt.semantic_reference_graph(player).unwrap()
                    );
                }
            }
            if stage + 1 < stages {
                let pending = engine.pending_object_choice_decision().unwrap();
                let outcome = submit(
                    &mut engine,
                    PlayerId(1),
                    MagicCommand::ChooseObject {
                        decision_id: pending.id,
                        decision_revision: pending.expected_revision,
                        object: pending.candidates[0],
                    },
                    1880 + u64::try_from(stage).unwrap(),
                );
                assert!(
                    matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
                    "{outcome:?}"
                );
            }
        }
    }
    let source =
        include_str!("../../../compliance/cases/foundation/05-effects/cloak-inspected-two.mtg");
    let engine = fixture(source, 1);
    for viewer in engine.players() {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let decoded = vizier_magic_wire::decode_reference_graph(
            &vizier_magic_wire::encode_reference_graph(&graph).unwrap(),
            engine.card_pack(),
        )
        .unwrap();
        assert_eq!(decoded, graph);
        if viewer == PlayerId(1) {
            let rebuilt = root(&engine, viewer);
            assert_eq!(graph, rebuilt.semantic_reference_graph(viewer).unwrap());
            assert_eq!(
                graph
                    .pending_object_choice
                    .as_ref()
                    .unwrap()
                    .inspected
                    .len(),
                5
            );
        } else {
            // A private wait is an observation, not an executable continuation.
            assert!(graph.pending);
            assert!(graph.pending_object_choice.is_none());
            assert_eq!(graph.decision_control.unwrap().subject, PlayerId(1));
            assert!(matches!(
                rebuild(&engine, &decoded, &truth(&engine, &decoded)),
                Err(vizier_magic::SimulationError::IncompleteKnowledge)
            ));
        }
    }
    let finished = fixture(source, 5);
    for viewer in finished.players() {
        let rebuilt = root(&finished, viewer);
        assert_eq!(
            finished.semantic_reference_graph(viewer).unwrap(),
            rebuilt.semantic_reference_graph(viewer).unwrap()
        );
    }
}
