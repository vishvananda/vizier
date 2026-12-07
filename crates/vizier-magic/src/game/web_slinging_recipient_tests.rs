//! Paired recipient and independent-root checks at Web-slinging's casting boundaries.
use crate::{MagicEngine, ViewerProjection};
use vizier_core::{MatchId, PlayerId};

pub(super) fn assert_roots(engine: &MagicEngine, boundary: &str) {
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
        let view = engine
            .player_view(
                &mut ViewerProjection::for_player_view(viewer, 7),
                cursor,
                |player, kind| {
                    Some(crate::SemanticLocation {
                        region: crate::SemanticRegionHandle(
                            u64::from(player.0) * 10 + kind as u64 + 1,
                        ),
                        container: None,
                    })
                },
            )
            .expect("Web-slinging recipient export");
        assert_eq!(view.view().viewer, viewer);
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("Web-slinging graph");
        let root = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([u8::try_from(viewer.0).unwrap(); 16]),
            [41; 32],
            engine.card_pack().clone(),
            &graph,
            &hypothesis(engine, &graph),
        );
        if graph.pending
            && graph.pending_modes.is_none()
            && graph.pending_targets.is_none()
            && graph.pending_payment.is_none()
        {
            // A nonacting recipient sees the suspension, not the hidden casting decision.
            assert!(
                matches!(root, Err(crate::SimulationError::IncompleteKnowledge)),
                "concealed decision must not create an omniscient root"
            );
        } else {
            let root = root.unwrap_or_else(|error| panic!("independent Web-slinging root at {boundary}: {error:?}; viewer={viewer:?}; stage={:?}", engine.in_flight.as_ref().map(|cursor| &cursor.stage))).0;
            assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
        }
    }
}

// The root constructor requires an explicit hypothesis for a departed physical
// card now in a hidden hand. This chooses a compatible slot, without exporting
// a native identity link or granting the other recipient hand knowledge.
fn hypothesis(
    engine: &MagicEngine,
    graph: &crate::SemanticReferenceGraph,
) -> crate::SemanticRootHypothesis {
    let mut hypothesis = crate::game::test_support::recipient_truth(engine, graph);
    for snapshot in &graph.snapshots {
        if !matches!(
            snapshot.incarnation,
            crate::SemanticIncarnation::Departed(_)
        ) || snapshot.representation.is_token()
            || hypothesis.successors.contains_key(&snapshot.handle)
        {
            continue;
        }
        let Some(definition) = snapshot.representation.card_definition() else {
            continue;
        };
        if snapshot.owner == graph.viewer {
            if let Some(card) = graph
                .recipient_hand
                .iter()
                .find(|card| card.definition == definition)
            {
                hypothesis.successors.insert(snapshot.handle, card.handle);
            }
        } else if let Some(index) = hypothesis
            .hands
            .get(&snapshot.owner)
            .and_then(|cards| cards.iter().position(|card| *card == definition))
        {
            hypothesis.hidden_successors.insert(
                snapshot.handle,
                crate::SemanticHiddenCardSlot {
                    owner: snapshot.owner,
                    zone: crate::state::ZoneKind::Hand,
                    index: u32::try_from(index).unwrap(),
                },
            );
        }
    }
    hypothesis
}
