//! Constrained untap choices remain recipient-bound through a turn replacement.

use super::*;

#[test]
fn constrained_untap_view_binds_ordered_candidates() {
    let engine = crate::game::combat_tests::time_vault::continuation::prepared_constrained_for_recipient_root(false);
    let player = projected_view(&engine, PlayerId(2));
    assert_changed_decision_rejected(
        engine.card_pack(),
        &player,
        "decision.object_choice.options",
        |view| {
            let choice = view.object_choice.as_mut().expect("untap choice");
            choice.candidates.reverse();
        },
    );
}

#[test]
fn constrained_untap_after_turn_replacement_builds_an_independent_root() {
    for skip in [false, true] {
        let engine = crate::game::combat_tests::time_vault::continuation::prepared_constrained_for_recipient_root(skip);
        assert_constrained_root(engine, skip, 0);
    }
}

#[test]
fn constrained_untap_with_prior_land_choice_builds_an_independent_root() {
    for skip in [false, true] {
        let engine = crate::game::combat_tests::time_vault::continuation::prepared_partially_constrained_for_recipient_root(skip);
        assert_constrained_root(engine, skip, 1);
    }
}

#[test]
fn constrained_untap_retains_cleanup_without_disclosing_opponent_cards() {
    for skip in [false, true] {
        let engine = crate::game::combat_tests::time_vault::continuation::prepared_constrained_after_cleanup_for_recipient_root(skip);
        let viewer = if skip { PlayerId(1) } else { PlayerId(2) };
        let player = projected_view(&engine, viewer);
        let graph = player.recipient().graph();
        let choice = graph.pending_constrained_untap.as_ref().unwrap();
        if skip {
            assert_eq!(choice.prior_cleanup.len(), 1);
            assert_eq!(choice.hidden_cleanup_discard_count, None);
        } else {
            assert!(choice.prior_cleanup.is_empty());
            assert_eq!(choice.hidden_cleanup_discard_count, Some(1));
        }
        assert_constrained_root(engine.clone(), skip, 0);
        let facts = crate::RecipientPaymentFacts::from_view(
            engine.card_pack(),
            graph,
            player.recipient().knowledge(),
            player.recipient().rights(),
        )
        .unwrap();
        let sparse = MagicEngine::from_payment_facts_with_bindings(
            MatchId([239; 16]),
            [240; 32],
            engine.pack.clone(),
            graph,
            &facts,
        );
        if skip {
            let (root, bindings) = sparse.unwrap();
            let (context, _) = crate::game::analysis::simulation_actions::Context::semantic_seed(
                &root, &bindings, viewer,
            )
            .unwrap();
            assert_eq!(super::super::export(&root, &context).unwrap(), *graph);
        } else {
            // Unknown opponent slots have no native object identity. A payment
            // query must refuse to invent the earlier private discard.
            assert!(matches!(
                sparse,
                Err(crate::SimulationError::IncompleteKnowledge)
            ));
        }
        for invalid_count in [None, Some(0), Some(2)] {
            let mut invalid = graph.clone();
            let choice = invalid.pending_constrained_untap.as_mut().unwrap();
            if skip {
                if let Some(count) = invalid_count {
                    choice.prior_cleanup[0].minimum = count;
                    choice.prior_cleanup[0].maximum = count;
                } else {
                    choice.prior_cleanup.clear();
                }
            } else {
                choice.hidden_cleanup_discard_count = invalid_count;
            }
            assert!(
                MagicEngine::from_semantic_graph(
                    MatchId([239; 16]),
                    [240; 32],
                    engine.pack.clone(),
                    &invalid,
                    &truth(&engine, graph),
                )
                .is_err(),
                "invalid cleanup count {invalid_count:?}"
            );
        }
    }
}

#[test]
fn tied_smoke_source_and_unordered_candidates_rebind_in_recipient_root() {
    let engine = crate::game::combat_tests::time_vault::continuation::prepared_partially_constrained_for_recipient_root(false);
    let viewer = PlayerId(2);
    let mut graph = engine.semantic_reference_graph(viewer).expect("graph");
    let smoke = engine
        .pack
        .id_for_oracle("8aa97d25-cd51-4ceb-b7eb-af64f0914a8c")
        .expect("Smoke");
    let choice = graph
        .pending_constrained_untap
        .as_ref()
        .expect("untap choice");
    let other = graph
        .battlefield
        .iter()
        .find(|row| {
            row.representation.card_definition() == Some(smoke) && row.handle != choice.source
        })
        .expect("other Smoke")
        .handle;
    let choice = graph
        .pending_constrained_untap
        .as_mut()
        .expect("untap choice");
    assert!(choice.candidates.len() > 1);
    choice.source = other;
    choice.candidates.reverse();
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([197; 16]),
        [197; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("tied Smoke root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let answers = HypotheticalPosition::new(root, 197, bindings)
        .pending_answers(64)
        .expect("legal answers");
    assert!(!answers.choices.is_empty());
}

fn assert_constrained_root(engine: MagicEngine, skip: bool, chosen_count: usize) {
    let viewer = if skip { PlayerId(1) } else { PlayerId(2) };
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph
        .pending_constrained_untap
        .as_ref()
        .expect("constrained untap");
    assert_eq!(choice.decision_player, viewer);
    assert_eq!(choice.candidates.len(), 2);
    assert_eq!(choice.chosen.len(), chosen_count);
    assert_eq!(choice.turn_replacements.len(), 1);
    assert_eq!(choice.turn_replacements[0].is_some(), skip);
    let opponent = engine
        .semantic_reference_graph(engine.next_player(viewer))
        .expect("opponent graph");
    assert!(opponent.pending);
    assert!(opponent.pending_constrained_untap.is_none());

    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([130 + u8::from(skip); 16]),
        [130 + u8::from(skip); 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 130, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 131, bindings);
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
            panic!("constrained untap did not complete")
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
        assert!(
            actual
                .engine
                .semantic_reference_graph(viewer)
                .expect("next graph")
                .pending_optional_untap
                .is_some()
        );
    }
}
