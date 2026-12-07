//! The wire carries an exact static ability identity, never a private cursor.
use super::*;

pub(super) fn static_ability_choices_preserve_the_ordinal_and_refuse_other_shapes() {
    let (pack, mut message) = battlefield_fixture();
    let source = message.battlefield[0].handle;
    message.pending = true;
    message.decision_control = Some(proto::DecisionControl {
        subject: message.viewer,
        authority: message.viewer,
    });
    message.pending_object_choice = Some(proto::PendingObjectChoice {
        subject: source,
        subject_kind: 4,
        ability_ordinal: Some(1),
        command_player: message.viewer,
        decision_player: message.viewer,
        candidates: vec![source],
        ..Default::default()
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("static identity");
    assert_eq!(
        graph.pending_object_choice.as_ref().unwrap().subject,
        SemanticPendingSubject::ActivatedAbility {
            source: AnalysisHandle(source),
            ability_ordinal: 1
        },
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
        graph
    );
    for mutation in 0..8 {
        let mut invalid = message.clone();
        let pending = invalid.pending_object_choice.as_mut().unwrap();
        match mutation {
            0 => pending.ability_ordinal = None,
            1 => pending.subject_kind = 999,
            2 => pending.subject_kind = 2,
            3 => pending.origin = 1,
            4 => pending.ordered_inspection.push(source),
            5 => pending.command_player = message.viewer + 1,
            6 => invalid.codec_version = RECIPIENT_GRAPH_CODEC_VERSION - 1,
            7 => invalid.graph_schema = SemanticReferenceGraph::SCHEMA_VERSION - 1,
            _ => unreachable!(),
        }
        assert!(
            decode_reference_graph(&invalid.encode_to_vec(), &pack).is_err(),
            "mutation {mutation}"
        );
    }
}
