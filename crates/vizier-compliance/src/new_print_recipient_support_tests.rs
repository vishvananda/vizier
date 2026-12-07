//! Helpers for rebuilding printed card scenarios from serialized recipient views.
use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::{
    MagicEngine, SemanticLocation, SemanticRegionHandle, SemanticRootHypothesis, SimulationError,
    ViewerProjection,
};
pub(super) fn root(engine: &MagicEngine, viewer: PlayerId) -> Result<MagicEngine, SimulationError> {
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
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let decoded = vizier_magic_wire::decode_player_view(
        &vizier_magic_wire::encode_player_view(&view).unwrap(),
        engine.card_pack(),
    )
    .unwrap();
    assert_eq!(decoded, view);
    let graph = decoded.recipient().graph();
    let mut hypothesis = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(viewer).unwrap(),
        ..engine
            .recipient_audit_successors(&projection, &decoded)
            .unwrap()
    };
    for player in engine.players() {
        let (library, hand) = engine.hidden_zone_cards(player);
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(
            player,
            if player == viewer {
                graph
                    .recipient_hand
                    .iter()
                    .map(|card| card.definition)
                    .collect()
            } else {
                hand
            },
        );
    }
    MagicEngine::from_semantic_graph(
        MatchId([201; 16]),
        [202; 32],
        engine.card_pack().clone(),
        graph,
        &hypothesis,
    )
}

pub(super) fn object_in_zone(
    engine: &MagicEngine,
    oracle: &str,
    zone: vizier_magic::state::ZoneKind,
    owner: Option<PlayerId>,
) -> vizier_core::ObjectId {
    let id = engine
        .card_pack()
        .id_for_oracle(oracle)
        .expect("printed definition");
    let flow = engine.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(zone, owner).unwrap())
        .unwrap()
        .iter()
        .copied()
        .find(|object| {
            engine
                .state()
                .active_object(*object)
                .and_then(|row| row.representation.card_like())
                .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                == Some(id)
        })
        .expect("card in expected zone")
}
