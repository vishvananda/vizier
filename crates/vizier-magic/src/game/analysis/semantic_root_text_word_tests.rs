//! Text-word choices use the same bound target on an independent root.

use super::*;

#[test]
fn pending_text_word_choice_builds_an_independent_recipient_root() {
    let mut engine = crate::game::tests::text_words::engine();
    let mut command = 1;
    crate::game::tests::text_words::suspend_color_setter_shift(&mut engine, &mut command);
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph.pending_text_word.as_ref().expect("text-word choice");
    assert!(matches!(
        choice.subject,
        crate::SemanticPendingSubject::ResolutionSpell(_)
    ));
    assert!(
        graph
            .stack
            .iter()
            .any(|entry| entry.object == choice.target)
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opponent");
    assert!(opponent.pending && opponent.pending_text_word.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([89; 16]),
        [89; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 88, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 89, bindings);
    let answers = original.pending_answers(64).expect("answers");
    assert_eq!(rebuilt.pending_answers(64).expect("root answers"), answers);
    let answer = answers
        .choices
        .into_iter()
        .find(|answer| matches!(answer.kind, crate::SemanticDecisionKind::TextWord { .. }))
        .expect("replacement choice");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(&answer, 1024)
        .expect("original answer")
    else {
        panic!("original replacement did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(&answer, 1024)
        .expect("root answer")
    else {
        panic!("root replacement did not complete")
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
