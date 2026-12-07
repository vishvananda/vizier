//! A public skip-turn prompt is a complete recipient decision, including decline.

use super::*;
use crate::SimulationError;

#[test]
fn turn_replacement_builds_an_independent_recipient_root() {
    for (prior, discard) in [(false, false), (true, false), (false, true), (true, true)] {
        let engine = crate::game::combat_tests::time_vault::continuation::prepared_turn_replacement_for_recipient_root(prior, discard);
        let viewer = if prior { PlayerId(1) } else { PlayerId(2) };
        let graph = engine.semantic_reference_graph(viewer).expect("graph");
        let choice = graph
            .pending_turn_replacement
            .as_ref()
            .expect("turn replacement");
        assert_eq!(choice.decision_player, viewer);
        assert_eq!(choice.options.len(), 1);
        assert_eq!(choice.turn_replacements.len(), usize::from(prior));
        assert_eq!(choice.prior_cleanup.len(), usize::from(prior && discard));
        assert_eq!(
            choice.hidden_cleanup_discard_count,
            (discard && !prior).then_some(1)
        );
        if discard {
            let mut incomplete = graph.clone();
            let choice = incomplete.pending_turn_replacement.as_mut().unwrap();
            choice.prior_cleanup.clear();
            choice.hidden_cleanup_discard_count = None;
            assert!(matches!(
                MagicEngine::from_semantic_graph(
                    MatchId([131; 16]),
                    [131; 32],
                    engine.pack.clone(),
                    &incomplete,
                    &truth(&engine, &graph),
                ),
                Err(SimulationError::InvalidObservation)
            ));
        }
        let presented = projected_view(&engine, viewer);
        let visible = presented
            .view()
            .replacement
            .as_ref()
            .expect("visible turn replacement");
        let bound = presented
            .recipient()
            .graph()
            .pending_turn_replacement
            .as_ref()
            .expect("bound turn replacement");
        assert_eq!(visible.options[0].source, Some(bound.options[0].0));
        let opponent = engine
            .semantic_reference_graph(engine.next_player(viewer))
            .expect("opponent graph");
        assert!(opponent.pending);
        assert!(opponent.pending_turn_replacement.is_none());

        let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([132 + u8::from(prior); 16]),
            [132 + u8::from(prior); 32],
            engine.pack.clone(),
            &graph,
            &truth(&engine, &graph),
        )
        .expect("independent root");
        assert_eq!(
            root.semantic_reference_graph(viewer).expect("root graph"),
            graph
        );
        let original = HypotheticalPosition::new(engine, 132, BTreeMap::new());
        let rebuilt = HypotheticalPosition::new(root, 133, bindings);
        let rollout = original.legal_actions(64).expect("reduced rollout actions");
        assert!(rollout.actions.iter().any(|action| {
            matches!(
                action.kind,
                crate::SimulationActionKind::ChooseReplacement(0)
            )
        }));
        let decline = rollout
            .actions
            .iter()
            .find(|action| {
                matches!(
                    action.kind,
                    crate::SimulationActionKind::ChooseReplacement(0)
                )
            })
            .expect("decline action");
        assert!(matches!(
            original.fork_after(decline, 100_000),
            Ok(SimulationTransition::Complete { .. })
        ));
        let answers = original.pending_answers(64).expect("answers");
        assert_eq!(answers.choices.len(), 2);
        assert!(answers.choices.iter().any(|answer| {
            matches!(answer.kind, crate::SemanticDecisionKind::DeclineReplacement)
        }));
        assert_eq!(rebuilt.pending_answers(64).expect("root answers"), answers);
        for answer in answers.choices {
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
                panic!("turn replacement did not complete")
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
    }
}
