//! A forced mana choice rebinds to the same visible lands in an independent root.

use super::*;

#[test]
fn drain_power_mana_choice_builds_an_independent_recipient_root() {
    let engine = crate::game::tests::adventure_followups::suspended_drain_power();
    let viewer = PlayerId(2);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph
        .pending_mana_ability_choice
        .as_ref()
        .expect("mana choice");
    assert_eq!(choice.lands.len(), 1);
    assert!(choice.selected_sources.is_empty());
    assert_eq!(choice.candidates.len(), 2);
    assert_ne!(choice.candidates[0], choice.candidates[1]);
    let player = projected_view(&engine, viewer);
    assert_changed_decision_rejected(
        engine.card_pack(),
        &player,
        "decision.mana_ability.options",
        |view| {
            view.mana_ability
                .as_mut()
                .expect("mana choice")
                .sources
                .reverse();
        },
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("opponent graph");
    assert!(opponent.pending && opponent.pending_mana_ability_choice.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([95; 16]),
        [95; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 94, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 95, bindings);
    let answers = original.pending_answers(64).expect("answers");
    assert_eq!(rebuilt.pending_answers(64).expect("root answers"), answers);
    let answer = answers
        .choices
        .into_iter()
        .find(|answer| matches!(answer.kind, crate::SemanticDecisionKind::ManaAbility(_)))
        .expect("mana choice answer");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(&answer, 1024)
        .expect("original answer")
    else {
        panic!("original mana choice did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(&answer, 1024)
        .expect("root answer")
    else {
        panic!("root mana choice did not complete")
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

#[test]
fn drain_power_retains_selected_mana_source_on_root() {
    let mut engine = crate::game::tests::adventure_followups::suspended_drain_power_with_lands(2);
    crate::game::tests::adventure_followups::choose_first_forced_mana(&mut engine);
    let graph = engine.semantic_reference_graph(PlayerId(2)).expect("graph");
    let choice = graph.pending_mana_ability_choice.as_ref().expect("choice");
    assert_eq!(choice.lands.len(), 2);
    assert_eq!(choice.selected_sources.len(), 1);
    assert_eq!(
        projected_view(&engine, PlayerId(2))
            .view()
            .mana_ability
            .as_ref()
            .expect("remaining mana choice")
            .sources
            .len(),
        choice.candidates.len()
    );
    let mut forged = graph.clone();
    forged
        .pending_mana_ability_choice
        .as_mut()
        .expect("choice")
        .candidates[0]
        .ability_ordinal += 1;
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([97; 16]),
            [97; 32],
            engine.pack.clone(),
            &forged,
            &truth(&engine, &graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([96; 16]),
        [96; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(PlayerId(2))
            .expect("root graph"),
        graph
    );
}
