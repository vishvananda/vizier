//! Optional untap choices keep public skip-turn history without leaking the
//! pending decision to the other recipient.

use super::*;

#[test]
fn optional_untap_after_turn_replacement_builds_an_independent_root() {
    for (skip, constrained) in [(false, false), (true, false), (false, true), (true, true)] {
        let engine = crate::game::combat_tests::time_vault::continuation::prepared_optional_for_recipient_root(skip, constrained);
        let viewer = if skip { PlayerId(1) } else { PlayerId(2) };
        let graph = engine.semantic_reference_graph(viewer).expect("graph");
        let choice = graph
            .pending_optional_untap
            .as_ref()
            .expect("optional untap");
        assert_eq!(choice.decision_player, viewer);
        assert_eq!(choice.turn_replacements.len(), 1);
        assert_eq!(choice.turn_replacements[0].is_some(), skip);
        assert_eq!(choice.constrained_choices.len(), usize::from(constrained));
        let opponent = engine
            .semantic_reference_graph(engine.next_player(viewer))
            .expect("opponent graph");
        assert!(opponent.pending);
        assert!(opponent.pending_optional_untap.is_none());

        let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([128 + u8::from(skip); 16]),
            [128 + u8::from(skip); 32],
            engine.pack.clone(),
            &graph,
            &truth(&engine, &graph),
        )
        .expect("independent root");
        assert_eq!(
            root.semantic_reference_graph(viewer).expect("root graph"),
            graph
        );

        let original = HypotheticalPosition::new(engine, 128, BTreeMap::new());
        let rebuilt = HypotheticalPosition::new(root, 129, bindings);
        let answers = original.pending_answers(64).expect("answers");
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
                panic!("optional untap did not complete")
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

#[test]
fn opponent_cleanup_choice_stays_hidden_through_optional_untap_view() {
    let engine = crate::game::combat_tests::time_vault::continuation::prepared_optional_after_private_cleanup_for_recipient_view();
    let viewer = PlayerId(2);
    let graph = engine
        .semantic_reference_graph(viewer)
        .expect("private graph");
    let choice = graph
        .pending_optional_untap
        .as_ref()
        .expect("optional untap");
    assert_eq!(choice.hidden_cleanup_discard_count, Some(1));
    assert!(choice.prior_cleanup.is_empty());
    let opponent = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("other graph");
    assert!(opponent.pending_optional_untap.is_none());
}
