//! Restore each three-player view using the ordinary hidden-state hypothesis.
use super::{A, B, C, RUBY};
use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{CardLikeRepresentation, ZoneKind};
use vizier_magic_wire::{
    MagicEngine, SemanticLocation, SemanticRegionHandle, SemanticRootHypothesis, ViewerProjection,
};

pub(super) fn three_player_root(engine: &MagicEngine, viewer: PlayerId) -> MagicEngine {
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
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let decoded = vizier_magic_wire::decode_player_view(&bytes, engine.card_pack()).unwrap();
    assert_eq!(decoded, view);
    let graph = decoded.recipient().graph();
    assert!(
        graph.visible_other_hands.is_empty(),
        "no opponent hand identity is exposed"
    );
    let mut hypothesis = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(viewer).unwrap(),
        ..engine
            .recipient_audit_successors(&projection, &decoded)
            .unwrap()
    };
    let flow = engine.state().active_flow_context().unwrap();
    for player in [A, B, C] {
        let definitions = |kind| {
            flow.objects_in(flow.location(kind, Some(player)).unwrap())
                .unwrap()
                .iter()
                .map(|object| {
                    flow.objects()
                        .find(|(id, _)| id == object)
                        .unwrap()
                        .1
                        .representation
                        .card_like()
                        .and_then(CardLikeRepresentation::card_definition)
                        .unwrap()
                })
                .collect::<Vec<_>>()
        };
        let mut library = definitions(ZoneKind::Library);
        library.reverse();
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(player, definitions(ZoneKind::Hand));
    }
    MagicEngine::from_semantic_graph(
        MatchId([199; 16]),
        [199; 32],
        engine.card_pack().clone(),
        graph,
        &hypothesis,
    )
    .expect("independent three-player root")
}

pub(super) fn ruby_in_hand(game: &MagicEngine) -> usize {
    let definition = game.card_pack().id_for_oracle(RUBY).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Hand, Some(A)).unwrap())
        .unwrap()
        .iter()
        .filter(|object| {
            flow.objects().any(|(id, state)| {
                id == **object
                    && state
                        .representation
                        .card_like()
                        .and_then(CardLikeRepresentation::card_definition)
                        == Some(definition)
            })
        })
        .count()
}
