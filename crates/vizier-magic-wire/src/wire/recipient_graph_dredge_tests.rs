//! The remaining draw count is a positive optional recipient continuation.
use super::*;

pub(super) fn dredge_remaining_draws_round_trip_and_reject_invalid_counts() {
    let (pack, mut message) = reach(|graph| !graph.pending && !graph.battlefield.is_empty());
    message.pending = true;
    message.pending_draw_replacement = Some(proto::PendingDrawReplacement {
        command_player: 1,
        decision_player: 1,
        draw_player: 1,
        options: vec![message.battlefield[0].handle],
        spell: None,
        prior: Vec::new(),
        occurrence: 0,
        remaining_draws: Some(2),
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).unwrap();
    assert_eq!(
        graph
            .pending_draw_replacement
            .as_ref()
            .unwrap()
            .remaining_draws,
        Some(2)
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
        graph
    );
    for invalid in [0, -1] {
        message
            .pending_draw_replacement
            .as_mut()
            .unwrap()
            .remaining_draws = Some(invalid);
        assert_eq!(rejection(&pack, &message), WireErrorKind::OutOfRange);
        let mut invalid_graph = graph.clone();
        invalid_graph
            .pending_draw_replacement
            .as_mut()
            .unwrap()
            .remaining_draws = Some(invalid);
        assert!(encode_reference_graph(&invalid_graph).is_err());
    }
    message
        .pending_draw_replacement
        .as_mut()
        .unwrap()
        .remaining_draws = Some(2);
    message.graph_schema = SemanticReferenceGraph::SCHEMA_VERSION - 1;
    assert_eq!(
        rejection(&pack, &message),
        WireErrorKind::UnsupportedVersion
    );
}
