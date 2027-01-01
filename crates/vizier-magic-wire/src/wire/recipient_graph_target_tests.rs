//! Decode target continuations with checked authority, subjects, and candidates.

use prost::Message;
use vizier_magic::{AnalysisHandle, SemanticPendingSubject};
use vizier_protocol::vizier::recipient::v1 as proto;

use super::super::{WireErrorKind, decode_reference_graph, encode_reference_graph};
use super::{battlefield_spell_fixture, rejection, spell_fixture};

#[test]
fn pending_targets_require_schema_37_and_checked_candidates() {
    let (pack, mut message) = battlefield_spell_fixture();
    message.pending = true;
    let mut announcement = message.stack[0].references.clone().expect("references");
    announcement.source = None;
    announcement.paid_cost = None;
    announcement.activated = None;
    announcement.triggered = None;
    message.pending_targets = Some(proto::PendingTargets {
        ordered_triggers: Vec::new(),
        entry_aura: None,
        entry_mode_position: None,
        entry_values: Vec::new(),
        entry_integers: Vec::new(),
        entry_defenders: Vec::new(),
        purpose: 1,
        cast_face: None,
        subject: message.stack[0].object,
        subject_kind: 2,
        command_player: 1,
        decision_player: 1,
        groups: vec![proto::PendingTargetGroup {
            id: 1,
            minimum: 1,
            maximum: 1,
            ordered: false,
            allow_repeated: false,
            candidate_partitions: Vec::new(),
            relations: Vec::new(),
            legal_targets: vec![proto::Target {
                kind: Some(proto::target::Kind::Player(2)),
            }],
            division_total: None,
            division_at_most: false,
        }],
        announcement: Some(announcement),
        ability_ordinal: None,
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("targets");
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old_schema = message.clone();
    old_schema.graph_schema = 36;
    assert_eq!(
        rejection(&pack, &old_schema),
        WireErrorKind::UnsupportedVersion
    );
    let mut unexpected_attachment = message.clone();
    unexpected_attachment
        .pending_targets
        .as_mut()
        .expect("targets")
        .entry_aura = Some(message.battlefield[0].handle);
    assert_eq!(
        rejection(&pack, &unexpected_attachment),
        WireErrorKind::InvalidId
    );
    let mut missing_attachment = message.clone();
    missing_attachment
        .pending_targets
        .as_mut()
        .expect("targets")
        .purpose = 7;
    assert_eq!(
        rejection(&pack, &missing_attachment),
        WireErrorKind::InvalidId
    );
    message.pending_targets.as_mut().expect("targets").groups[0].legal_targets[0].kind = None;
    assert_eq!(rejection(&pack, &message), WireErrorKind::MissingField);
}

#[test]
fn pending_ability_targets_require_schema_38_and_a_typed_subject() {
    let (pack, mut message) = spell_fixture();
    message.pending = true;
    let mut announcement = message.stack[0].references.clone().expect("references");
    announcement.source = None;
    announcement.paid_cost = None;
    announcement.activated = None;
    announcement.triggered = None;
    message.pending_targets = Some(proto::PendingTargets {
        ordered_triggers: Vec::new(),
        entry_aura: None,
        entry_mode_position: None,
        entry_values: Vec::new(),
        entry_integers: Vec::new(),
        entry_defenders: Vec::new(),
        purpose: 1,
        cast_face: None,
        subject: message.stack[0].object,
        subject_kind: 3,
        command_player: 1,
        decision_player: 1,
        groups: vec![],
        announcement: Some(announcement),
        ability_ordinal: None,
    });
    let graph = decode_reference_graph(&message.encode_to_vec(), &pack).expect("ability targets");
    assert_eq!(
        graph.pending_targets.as_ref().expect("targets").subject,
        SemanticPendingSubject::ResolutionAbility(AnalysisHandle(message.stack[0].object))
    );
    assert_eq!(
        decode_reference_graph(&encode_reference_graph(&graph).expect("encode"), &pack)
            .expect("decode"),
        graph
    );
    let mut old = message.clone();
    old.graph_schema = 37;
    assert_eq!(rejection(&pack, &old), WireErrorKind::UnsupportedVersion);
    message
        .pending_targets
        .as_mut()
        .expect("targets")
        .subject_kind = 0;
    assert_eq!(rejection(&pack, &message), WireErrorKind::InvalidDomain);
}

/// A target that was an ability crosses the wire by its own name.
#[test]
fn a_departed_ability_target_round_trips() {
    let target = vizier_magic::SemanticReferenceTarget::DepartedAbility;
    let encoded = super::super::encode_semantic_target(&target).unwrap();
    let reference = |_| unreachable!("no object reference");
    assert_eq!(
        super::super::decode_semantic_target(encoded, &reference).unwrap(),
        target
    );
}
