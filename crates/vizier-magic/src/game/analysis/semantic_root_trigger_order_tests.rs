//! A real ready trigger queue can be rebound without exporting trigger IDs.

use super::*;
use crate::SemanticTransition;
use crate::game::in_flight::{InFlightAction, InFlightStage};

#[test]
fn ready_trigger_order_builds_an_independent_recipient_root() {
    crate::game::token_attachment_counters::runtime_tests::each_grant_captures_its_own_excluded_aura_and_survives_checkpoint();
    crate::game::token_attachment_counters::runtime_tests::departed_host_uses_frozen_attachments_and_keeps_each_grant_identity();
    crate::game::token_attachment_counters::runtime_tests::departed_token_host_preserves_attachments_in_both_recipient_roots();

    let engine = crate::game::tests::trigger_order::prepared_for_recipient_root(400);
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let order = graph.pending_trigger_order.as_ref().expect("trigger queue");
    assert_eq!(order.decision_player, viewer);
    assert_eq!(order.queued.len(), 2);
    assert!(
        engine
            .semantic_reference_graph(PlayerId(2))
            .expect("opponent graph")
            .pending_trigger_order
            .is_none()
    );
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([126; 16]),
        [126; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 126, BTreeMap::new())
        .into_semantic_position()
        .expect("original semantic position");
    let rebuilt = HypotheticalPosition::new(root, 127, bindings)
        .into_semantic_position()
        .expect("root semantic position");
    let answers = original.pending_answers(64).expect("answers");
    assert_eq!(rebuilt.pending_answers(64).expect("root answers"), answers);
    let answer = answers.choices.into_iter().next().expect("order");
    let actual = original
        .fork_after_answer(&answer, 100_000)
        .expect("original answer");
    let hypothetical = rebuilt
        .fork_after_answer(&answer, 100_000)
        .expect("root answer");
    let (
        SemanticTransition::Complete {
            position: actual, ..
        },
        SemanticTransition::Complete {
            position: hypothetical,
            ..
        },
    ) = (actual, hypothetical)
    else {
        panic!("trigger order did not complete")
    };
    assert_eq!(
        hypothetical.references(viewer).expect("root result"),
        actual.references(viewer).expect("original result")
    );
}

#[test]
fn hidden_queued_trigger_source_keeps_only_the_pending_marker() {
    let mut engine = crate::game::tests::trigger_order::prepared_for_recipient_root(500);
    let viewer = PlayerId(1);
    let hidden = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))[0];
    let (game, flow) = (engine.state.root_game, engine.active_flow_id());
    let trigger = &mut engine
        .state
        .instances
        .get_mut(game)
        .expect("game")
        .flows
        .get_mut(flow)
        .expect("flow")
        .pending_triggers[1];
    let crate::state::PendingTriggerOrigin::Card { source, .. } = &mut trigger.origin else {
        panic!("card trigger")
    };
    *source = crate::state::ObjectReference::Live(hidden);
    let previous = engine.in_flight.as_ref().expect("ordering cursor");
    let InFlightStage::TriggerOrder { candidates } = &previous.stage else {
        panic!("ordering cursor")
    };
    let (meta, candidates) = (previous.meta, candidates.clone());
    engine.in_flight = Some(
        InFlightAction::for_trigger_order(&engine.state, meta, viewer, candidates)
            .expect("updated cursor"),
    );
    assert!(engine.validate_in_flight().is_ok());
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    assert!(graph.pending);
    assert!(graph.pending_trigger_order.is_none());
}
