//! Retired resolvers use the ability namespace, never a card reference.
use super::*;
use vizier_magic::{SemanticAbilityHandle, SemanticResolvingReference};

#[test]
fn retired_resolvers_require_schema_122_and_one_identity_namespace() {
    let (pack, mut message) = spell_fixture();
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    message.resolving = None;
    message.resolving_ability = Some(90);
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).unwrap();
    assert_eq!(
        graph.resolving,
        Some(SemanticResolvingReference::Ability(SemanticAbilityHandle(
            90
        )))
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
        graph
    );
    let subject = SemanticPendingSubject::RetainedResolutionAbility(SemanticAbilityHandle(90));
    let (handle, kind, ordinal) = super::super::pending_subject::encode_pending_subject(subject);
    assert_eq!(kind, 9);
    assert_eq!(
        super::super::pending_subject::semantic_pending_subject(handle, kind, ordinal, "test")
            .unwrap(),
        subject
    );
    let mut invalid = message.clone();
    invalid.graph_schema = 121;
    assert_eq!(
        rejection(&pack, &invalid),
        WireErrorKind::UnsupportedVersion
    );
    let mut invalid = message.clone();
    invalid.resolving_ability = Some(0);
    assert_eq!(rejection(&pack, &invalid), WireErrorKind::InvalidId);
    let mut invalid = message;
    invalid.resolving = Some(encode_reference(
        &ids::reference(&SemanticObjectReference::Present(AnalysisHandle(
            invalid.stack[0].object,
        )))
        .unwrap(),
    ));
    assert_eq!(rejection(&pack, &invalid), WireErrorKind::InvalidDomain);
}
