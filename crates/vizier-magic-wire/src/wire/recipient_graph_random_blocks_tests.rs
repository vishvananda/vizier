//! Wire shape only; the engine independently proves the effect and pile prefix.
use super::*;
use vizier_magic::{SemanticEffectHandle, SemanticObjectChoiceOrigin};

#[test]
fn effect_owned_block_piles_require_schema_120_and_direct_origin() {
    let (pack, mut message) = battlefield_fixture();
    let candidate = message.battlefield[0].handle;
    message.pending = true;
    message.decision_control = Some(proto::DecisionControl {
        subject: message.viewer,
        authority: message.viewer,
    });
    message.pending_object_choice = Some(proto::PendingObjectChoice {
        subject: 90,
        subject_kind: 7,
        command_player: message.viewer,
        decision_player: message.viewer,
        candidates: vec![candidate],
        ..Default::default()
    });
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).unwrap();
    let choice = graph.pending_object_choice.as_ref().unwrap();
    assert_eq!(
        choice.subject,
        SemanticPendingSubject::SpecialAction(SemanticEffectHandle(90))
    );
    assert_eq!(choice.origin, SemanticObjectChoiceOrigin::Direct);
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
        graph
    );
    let mut previous = message.clone();
    previous.graph_schema = 119;
    assert_eq!(
        rejection(&pack, &previous),
        WireErrorKind::UnsupportedVersion
    );
    for origin in [1, 2, 3, 4, u32::MAX] {
        let mut forged = message.clone();
        forged.pending_object_choice.as_mut().unwrap().origin = origin;
        assert!(decode_reference_graph(&forged.encode_to_vec(), &pack).is_err());
    }
    let mut forged = message;
    forged
        .pending_object_choice
        .as_mut()
        .unwrap()
        .ordered_inspection
        .push(candidate);
    assert!(decode_reference_graph(&forged.encode_to_vec(), &pack).is_err());
    let mut forged = graph;
    forged.pending_object_choice.as_mut().unwrap().origin =
        SemanticObjectChoiceOrigin::EvaluatedDiscard;
    assert!(encode_reference_graph(&forged).is_err());
}
