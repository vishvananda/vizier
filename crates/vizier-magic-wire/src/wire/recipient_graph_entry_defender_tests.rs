//! Rule-specific target-shaped continuations retain their public purpose.
use super::*;
pub(super) fn check_player_choice_purposes() {
    use vizier_magic::SemanticTargetChoicePurpose as Purpose;
    let (pack, mut message) = battlefield_spell_fixture();
    assert_eq!(message.graph_schema, SemanticReferenceGraph::SCHEMA_VERSION);
    message.pending = true;
    let mut announcement = message.stack[0].references.clone().unwrap();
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
        purpose: 2,
        subject: message.stack[0].object,
        subject_kind: 3,
        command_player: 1,
        decision_player: 1,
        groups: vec![proto::PendingTargetGroup {
            id: 0,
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
        cast_face: None,
    });
    for (tag, purpose) in [
        (1, Purpose::Targets),
        (2, Purpose::TargetChooser),
        (3, Purpose::ResolutionOpponent),
        (4, Purpose::ResolutionNumber),
    ] {
        message.pending_targets.as_mut().unwrap().purpose = tag;
        let graph = decode_reference_graph(&message.encode_to_vec(), &pack).unwrap();
        assert_eq!(graph.pending_targets.as_ref().unwrap().purpose, purpose);
        assert_eq!(
            decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap(),
            graph
        );
    }
    message.pending_targets.as_mut().unwrap().purpose = 2;
    for mutation in 0..9 {
        let mut forged = message.clone();
        let choice = forged.pending_targets.as_mut().unwrap();
        match mutation {
            0 => forged.graph_schema = 117,
            1 => choice.purpose = 0,
            2 => choice.purpose = 5,
            3 => choice.groups[0].maximum = 2,
            4 => choice.groups[0].division_total = Some(1),
            5 => choice.groups[0].ordered = true,
            6 => choice.groups.clear(),
            7 => {
                choice.groups[0].legal_targets[0].kind =
                    encode_semantic_target(&SemanticReferenceTarget::Object(
                        SemanticObjectReference::Present(AnalysisHandle(message.stack[0].object)),
                    ))
                    .unwrap()
                    .kind;
            }
            8 => {
                let duplicate = choice.groups[0].legal_targets[0];
                choice.groups[0].legal_targets.push(duplicate);
            }
            _ => unreachable!(),
        }
        assert!(decode_reference_graph(&forged.encode_to_vec(), &pack).is_err());
    }
}
