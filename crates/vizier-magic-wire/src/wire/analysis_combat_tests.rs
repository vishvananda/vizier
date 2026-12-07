use super::*;
use vizier_core::DenseId;
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    AnalysisCardSlot, AnalysisIdentity, AnalysisKnownCard, AnalysisPermanent,
    AnalysisPermanentFacts, AnalysisZone,
};

fn observation() -> CombatAnalysisObservation {
    CombatAnalysisObservation {
        profile: CombatAnalysisProfileId::PrintedCombatV1,
        cardpack_hash: Hash256([9; 32]),
        viewer: PlayerId(1),
        players: vec![
            AnalysisPlayer {
                id: PlayerId(1),
                life: 10,
            },
            AnalysisPlayer {
                id: PlayerId(2),
                life: 12,
            },
        ],
        battlefield: vec![AnalysisPermanent {
            handle: AnalysisHandle(1),
            facts: AnalysisPermanentFacts {
                identity: AnalysisIdentity::Card(DenseId::from_index(0)),
                owner: PlayerId(1),
                controller: PlayerId(1),
                tapped: false,
                phased_out: false,
                face_down: false,
                damage: 0,
                power: Some(2),
                toughness: Some(2),
                counters: Vec::new(),
                colors: vec![vizier_content_magic::ManaColor::Green],
            },
        }],
        zones: vec![AnalysisZone {
            kind: ZoneKind::Hand,
            owner: Some(PlayerId(1)),
            cards: vec![
                AnalysisCardSlot::Known(AnalysisKnownCard {
                    handle: AnalysisHandle(2),
                    definition: DenseId::from_index(1),
                    owner: PlayerId(1),
                }),
                AnalysisCardSlot::Unknown,
            ],
        }],
    }
}

#[test]
fn combat_analysis_round_trip_preserves_unknowns_and_snapshot_handles() {
    let value = observation();
    let bytes = encode_combat_observation(&value);
    assert_eq!(decode_combat_observation(&bytes).unwrap(), value);
    let parsed = wire::CombatObservation::decode(bytes.as_slice()).unwrap();
    assert_eq!(parsed.schema_version, 2);
    assert!(matches!(
        parsed.zones[0].cards[1].kind,
        Some(facts::card_slot::Kind::Unknown(_))
    ));
}

#[test]
fn combat_analysis_rejects_malformed_versions_hashes_and_facts() {
    let bytes = encode_combat_observation(&observation());
    let original = wire::CombatObservation::decode(bytes.as_slice()).unwrap();
    let mut invalid = original.clone();
    invalid.schema_version = 1;
    assert_eq!(
        decode_combat_observation(&invalid.encode_to_vec())
            .unwrap_err()
            .kind,
        WireErrorKind::UnsupportedVersion
    );
    invalid = original.clone();
    invalid.profile = 99;
    assert_eq!(
        decode_combat_observation(&invalid.encode_to_vec())
            .unwrap_err()
            .kind,
        WireErrorKind::UnsupportedVersion
    );
    invalid = original.clone();
    invalid.cardpack_hash.pop();
    assert_eq!(
        decode_combat_observation(&invalid.encode_to_vec())
            .unwrap_err()
            .kind,
        WireErrorKind::InvalidHash
    );
    invalid = original.clone();
    invalid.battlefield[0].identity = None;
    assert_eq!(
        decode_combat_observation(&invalid.encode_to_vec())
            .unwrap_err()
            .kind,
        WireErrorKind::MissingField
    );
    invalid = original.clone();
    invalid.battlefield[0].color_mask = 1 << 20;
    assert_eq!(
        decode_combat_observation(&invalid.encode_to_vec())
            .unwrap_err()
            .kind,
        WireErrorKind::InvalidBits
    );
    invalid = original;
    invalid.zones[0].cards[0].kind = None;
    assert_eq!(
        decode_combat_observation(&invalid.encode_to_vec())
            .unwrap_err()
            .kind,
        WireErrorKind::MissingField
    );
    assert_eq!(
        decode_combat_observation(&[0xff]).unwrap_err().kind,
        WireErrorKind::MalformedProtobuf
    );
}

#[test]
fn combat_analysis_bounds_messages_before_protobuf_allocation() {
    assert_eq!(
        decode_combat_observation(&vec![0; MAXIMUM_ANALYSIS_OBSERVATION_BYTES + 1])
            .unwrap_err()
            .kind,
        WireErrorKind::MessageTooLarge
    );
    assert_eq!(
        decode_combat_query(&[0; MAXIMUM_ANALYSIS_QUERY_BYTES + 1])
            .unwrap_err()
            .kind,
        WireErrorKind::MessageTooLarge
    );
}

#[test]
fn combat_analysis_bounds_small_messages_with_many_entries() {
    let bytes = encode_combat_observation(&observation());
    let mut wire = wire::CombatObservation::decode(bytes.as_slice()).unwrap();
    wire.zones[0].cards = vec![
        facts::CardSlot {
            kind: Some(facts::card_slot::Kind::Unknown(facts::UnknownCard {})),
        };
        MAX_COMBAT_ANALYSIS_CARDS + 1
    ];
    let bytes = wire.encode_to_vec();
    assert!(bytes.len() < MAXIMUM_ANALYSIS_OBSERVATION_BYTES);
    assert_eq!(
        decode_combat_observation(&bytes).unwrap_err().kind,
        WireErrorKind::CollectionTooLarge
    );
}

#[test]
fn combat_analysis_query_requires_an_epoch() {
    let query = CombatBlockQuery {
        blocker: AnalysisHandle(2),
        attacker: AnalysisHandle(3),
    };
    let (epoch, decoded) = decode_combat_query(&encode_combat_query(42, query)).unwrap();
    assert_eq!(epoch, 42);
    assert_eq!(decoded.blocker, query.blocker);
    assert_eq!(decoded.attacker, query.attacker);
    assert_eq!(
        decode_combat_query(&encode_combat_query(0, query))
            .unwrap_err()
            .kind,
        WireErrorKind::InvalidId
    );
}

#[test]
fn combat_analysis_never_encodes_indeterminate_as_false() {
    let parse = |result| {
        wire::CombatQueryResponse::decode(encode_combat_query_result(7, result).as_slice()).unwrap()
    };
    assert_eq!(
        parse(CombatQueryResult::Exact(false)).result,
        Some(wire::combat_query_response::Result::Exact(false))
    );
    for reason in [
        CombatAnalysisReason::UnknownIdentity,
        CombatAnalysisReason::IncompletePublicFacts,
        CombatAnalysisReason::InvalidHandle,
        CombatAnalysisReason::UnsupportedProfile,
    ] {
        assert!(
            matches!(parse(CombatQueryResult::Indeterminate(reason)).result,
            Some(wire::combat_query_response::Result::Indeterminate(value)) if value != 0)
        );
    }
}
