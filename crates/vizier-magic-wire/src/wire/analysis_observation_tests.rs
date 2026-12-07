use super::*;
use vizier_core::{MatchId, PlayerId};
use vizier_magic::{CardPack, MagicEngine};

const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";

fn twin(seed: u8, hidden: &str, reverse_known: bool) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let hidden = pack.id_for_oracle(hidden).unwrap();
    // Same known multiset; different private definitions, random state,
    // library order, and underlying object IDs for each known hand card.
    let top = if reverse_known {
        vec![forest, bears]
    } else {
        vec![bears, forest]
    };
    let mut ours = vec![hidden, forest, hidden];
    ours.extend(top);
    MagicEngine::new_with_opening_hands(
        MatchId([seed; 16]),
        [seed; 32],
        pack,
        [(PlayerId(1), ours), (PlayerId(2), vec![hidden; 5])],
        2,
    )
    .unwrap()
}

#[test]
fn complete_encoded_observation_is_equal_across_hidden_twins() {
    let first = twin(7, BEARS, false);
    let second = twin(93, BOLT, true);
    assert_ne!(
        first.state().canonical_hash(),
        second.state().canonical_hash()
    );
    let a = first.observe_for_analysis(PlayerId(1)).unwrap();
    let b = second.observe_for_analysis(PlayerId(1)).unwrap();
    assert_eq!(a, b);
    let bytes = encode_analysis_observation(&a);
    assert_eq!(bytes, encode_analysis_observation(&b));
    let decoded = wire::Observation::decode(bytes.as_slice()).unwrap();
    assert_eq!(decoded.schema_version, 1);
    assert_eq!(
        decoded.simulation_admission,
        wire::SimulationAdmission::PublicSemanticsIncomplete as i32
    );
    assert_eq!(
        decoded
            .zones
            .iter()
            .map(|zone| zone.cards.len())
            .sum::<usize>(),
        10
    );
    let hand = decoded
        .zones
        .iter()
        .find(|zone| {
            zone.owner == Some(2)
                && zone.kind == vizier_protocol::vizier::mtg::v2::ZoneKind::Hand as i32
        })
        .unwrap();
    assert_eq!(
        hand.cards,
        vec![
            wire::CardSlot {
                kind: Some(wire::card_slot::Kind::Unknown(wire::UnknownCard {}))
            };
            2
        ]
    );
    assert!(decoded.battlefield.is_empty());
}

#[test]
fn known_card_facts_are_serialized_and_viewer_scoped() {
    let first = twin(7, BEARS, false);
    let second = twin(7, BOLT, false);
    assert_ne!(
        encode_analysis_observation(&first.observe_for_analysis(PlayerId(2)).unwrap()),
        encode_analysis_observation(&second.observe_for_analysis(PlayerId(2)).unwrap())
    );
    for viewer in [PlayerId(0), PlayerId(3), PlayerId(u32::MAX)] {
        assert!(first.observe_for_analysis(viewer).is_err());
    }
}

#[test]
fn combat_analysis_wire_and_admission_are_equal_across_hidden_twins() {
    let first = twin(7, BEARS, false);
    let second = twin(93, BOLT, true);
    let a = first.observe_combat_for_analysis(PlayerId(1)).unwrap();
    let b = second.observe_combat_for_analysis(PlayerId(1)).unwrap();
    let encode = crate::encode_combat_observation;
    assert_eq!(encode(&a), encode(&b));
    assert_eq!(crate::decode_combat_observation(&encode(&a)).unwrap(), a);
    let error = |observation| {
        vizier_magic::ObservedCombatPosition::import(
            CardPack::from_json_lines(CARDS).unwrap(),
            observation,
        )
        .err()
    };
    assert_eq!(
        error(a),
        Some(vizier_magic::CombatAnalysisError::UnsupportedProfile)
    );
    assert_eq!(
        error(b),
        Some(vizier_magic::CombatAnalysisError::UnsupportedProfile)
    );
}
