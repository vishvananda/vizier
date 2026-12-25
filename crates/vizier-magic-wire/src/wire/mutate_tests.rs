use super::super::super::object::{decode_card_like, encode_card_like};
use super::*;
use vizier_core::ObjectId;

pub(super) fn mutation_components_and_event_round_trip() {
    use crate::state::{
        CardLikeRepresentation, CardSubstrate, ComponentArrangement, FaceOrientation, FaceState,
        ObjectReference,
    };
    use std::sync::Arc;
    let component = crate::state::CardComponentId::from_index(4);
    let card = CardLikeRepresentation {
        substrate: CardSubstrate::Components {
            definition: vizier_content_magic::CardDefId::from_index(2),
            components: Arc::new(vec![component]),
            arrangement: ComponentArrangement::Single { component },
        },
        face: FaceState {
            face: vizier_content_magic::FaceDefId::from_index(2),
            orientation: FaceOrientation::Normal,
            face_down: None,
            cast_method: None,
            mask_payment: None,
        },
        copy: None,
    };
    let mut token = card.clone();
    token.substrate = CardSubstrate::Token {
        definition: vizier_content_magic::TokenDefId::from_index(7),
        owner: PlayerId(1),
        created_by: ObjectReference::Live(ObjectId::from_parts(8, 1)),
        creation_colors: Some(
            vizier_content_magic::ColorSet::from_bits(
                vizier_content_magic::ManaColor::Blue.runtime_bit(),
            )
            .expect("blue token"),
        ),
        creation_x: Some(Box::new(vizier_magic::state::CreationSize {
            x: -3,
            toughness: Some(5),
        })),
    };
    let mut merged = card.clone();
    merged.substrate = CardSubstrate::Components {
        definition: vizier_content_magic::CardDefId::from_index(2),
        components: Arc::new(vec![component]),
        arrangement: ComponentArrangement::Mutated {
            parts: Arc::new(vec![card, token]),
            mutations: 1,
        },
    };
    assert_eq!(
        decode_card_like(encode_card_like(&merged)).expect("mixed mutation components"),
        merged
    );
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .unwrap();
    let definition = pack
        .id_for_oracle("14c8f55d-d177-4c25-a931-ebeb9e6062a0")
        .unwrap();
    let engine = MagicEngine::new(
        MatchId([17; 16]),
        [1; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![definition]),
            (PlayerId(2), vec![definition]),
        ],
    )
    .unwrap();
    let source = engine.state().objects().iter().next().unwrap().0;
    let spell = crate::state::propose_zone_changes(
        engine.state(),
        &crate::state::ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &crate::state::CharacteristicRules::default(),
        },
        &[crate::state::ZoneChangeRequest::retire(source)],
    )
    .unwrap();
    let event = CommittedEvent {
        sequence: EventSeq(9),
        provenance: crate::state::EventProvenance {
            source: crate::state::RulesSource::Rule(crate::state::RuleTag(702_140)),
            cause: crate::state::CauseRef::Rule(crate::state::RuleTag(702_140)),
            parent: None,
            transaction: crate::state::TransactionId(1),
        },
        visibility: crate::state::VisibilityScope::Public,
        kind: MagicEventKind::ObjectsMerged {
            target: ObjectId::from_parts(8, 1),
            over: false,
            spell,
        },
    };
    assert_eq!(
        decode_event(encode_event(&event), MatchId([17; 16])).expect("merge event"),
        event
    );
}
