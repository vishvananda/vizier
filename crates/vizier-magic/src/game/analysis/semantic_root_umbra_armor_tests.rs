//! Public destruction-replacement choices use recipient handles end to end.
use super::{projected_view, truth, try_projected_view_with_projection};
use crate::{HypotheticalPosition, MagicEngine, SimulationTransition, ViewerProjection};
use std::collections::BTreeMap;
use vizier_core::{MatchId, PlayerId};

pub(super) fn state_based_choices() {
    for (copies, shield, effect) in [
        (2, false, false),
        (1, true, false),
        (2, false, true),
        (1, true, true),
    ] {
        let engine = if effect {
            crate::game::umbra_armor_tests::pending_effect_choice(copies, shield)
        } else {
            crate::game::umbra_armor_tests::pending_damage_choice(copies, shield)
        };
        for viewer in [PlayerId(1), PlayerId(2)] {
            let player = projected_view(&engine, viewer);
            assert!(player.recipient().graph().pending);
        }
        let mut projection = ViewerProjection::for_player_view(PlayerId(1), 23);
        let player = try_projected_view_with_projection(&engine, PlayerId(1), &mut projection)
            .expect("view");
        let graph = player.recipient().graph();
        let bindings = graph
            .battlefield
            .iter()
            .map(|row| {
                (
                    row.handle,
                    projection.resolve(row.handle.0).expect("binding"),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let (root, restored_bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([90; 16]),
            [90; 32],
            engine.card_pack().clone(),
            graph,
            &truth(&engine, graph),
        )
        .expect("independent destruction root");
        let native = HypotheticalPosition::new(engine.clone(), 23, bindings);
        let rebuilt = HypotheticalPosition::new(root, 24, restored_bindings);
        let answers = native.pending_answers(64).expect("native issued choices");
        assert!(!answers.choices.is_empty());
        assert_eq!(
            rebuilt
                .pending_answers(64)
                .expect("recipient issued choices"),
            answers
        );
        for answer in answers.choices {
            let SimulationTransition::Complete {
                position: actual, ..
            } = native
                .fork_after_answer(&answer, 100_000)
                .expect("native answer")
            else {
                panic!("native answer did not complete");
            };
            let SimulationTransition::Complete {
                position: restored, ..
            } = rebuilt
                .fork_after_answer(&answer, 100_000)
                .expect("recipient answer")
            else {
                panic!("recipient answer did not complete");
            };
            assert_eq!(
                actual
                    .engine
                    .semantic_reference_graph(PlayerId(1))
                    .expect("native graph"),
                restored
                    .engine
                    .semantic_reference_graph(PlayerId(1))
                    .expect("recipient graph")
            );
        }
    }
}
