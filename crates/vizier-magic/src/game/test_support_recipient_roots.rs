//! Paired recipient and independent-root checks for live decisions and resolution.
use crate::{MagicEngine, ViewerProjection};
use vizier_core::{MatchId, PlayerId};

#[track_caller]
pub(in crate::game) fn assert_recipient_roots(engine: &MagicEngine) {
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    for viewer in [PlayerId(1), PlayerId(2)] {
        let cursor = ObservationCursor::new(
            StreamScope {
                session: engine.match_id().0,
                recipient: viewer,
                rules: engine.card_pack().ruleset().hash(),
                content: engine.card_pack().canonical_hash(),
                schema: CURSOR_SCHEMA,
            },
            Position {
                sequence: 0,
                digest: vizier_core::Hash256::ZERO,
            },
        )
        .unwrap();
        let mut projection = ViewerProjection::for_player_view(viewer, 7);
        let view = engine
            .player_view(&mut projection, cursor, |player, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .expect("casting recipient export");
        assert_eq!(view.view().viewer, viewer);
        let graph = view.recipient().graph();
        let hypothesis =
            crate::game::test_support::recipient_audit_truth(engine, &projection, &view);
        let root = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([u8::try_from(viewer.0).unwrap(); 16]),
            [41; 32],
            engine.card_pack().clone(),
            graph,
            &hypothesis,
        );
        if graph.pending
            && graph.pending_modes.is_none()
            && graph.pending_targets.is_none()
            && graph.pending_variables.is_none()
            && graph.pending_entry_values.is_none()
            && graph.pending_payment.is_none()
            && graph.pending_object_choice.is_none()
            && graph.pending_object_group.is_none()
            && graph.pending_value_choice.is_none()
            && graph.pending_trigger_order.is_none()
        {
            // A nonacting recipient sees the suspension, not a hidden decision.
            assert!(
                matches!(root, Err(crate::SimulationError::IncompleteKnowledge)),
                "concealed decision must not create an omniscient root"
            );
        } else {
            let root = root.expect("independent casting root").0;
            assert_eq!(
                root.semantic_reference_graph(viewer).unwrap(),
                engine.semantic_reference_graph(viewer).unwrap()
            );
        }
    }
}
