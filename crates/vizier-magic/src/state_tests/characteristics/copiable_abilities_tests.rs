use std::sync::Arc;

use super::*;
use crate::state::{CopyState, ObjectReference, Representation, RuleTag, Timestamp, ZoneKind};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_content_magic::{NumberExpr, NumberVariable};
use vizier_core::{MatchId, PlayerId};

fn fixture() -> (MagicEngine, ObjectState) {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .unwrap();
    let definition = pack.id_for_name("Mountain").unwrap();
    let engine = MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [92; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: ZoneKind::Hand,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    let object = engine.state().active_objects().next().unwrap().1.clone();
    (engine, object)
}

#[test]
fn printed_abilities_borrow_without_bypassing_numeric_or_catalog_validation() {
    let (engine, object) = fixture();
    let rules = CharacteristicRules::default();
    let catalog = engine.card_pack().catalog();
    let ids = copiable_ability_ids(&object, catalog, &rules).unwrap();
    assert!(matches!(ids, Cow::Borrowed(_)));
    assert_eq!(
        ids.as_ref(),
        copiable_values_for_object(&object, catalog, &rules)
            .unwrap()
            .abilities
            .as_slice()
    );

    let face_id = object.representation.card_like().unwrap().face.face;
    let mut changed = catalog.clone();
    let face = changed
        .faces
        .iter_mut()
        .find(|face| face.id == face_id)
        .unwrap();
    face.power = Some(NumberExpr::Variable(NumberVariable::ChosenX));
    assert_eq!(
        copiable_ability_ids(&object, &changed, &rules),
        Err(CharacteristicError::MissingChosenValue)
    );
    assert_eq!(
        copiable_values_for_object(&object, &changed, &rules),
        Err(CharacteristicError::MissingChosenValue)
    );

    let face = changed
        .faces
        .iter_mut()
        .find(|face| face.id == face_id)
        .unwrap();
    face.card = engine.card_pack().id_for_name("Forest").unwrap();
    assert_eq!(
        copiable_ability_ids(&object, &changed, &rules),
        Err(CharacteristicError::FaceDefinitionMismatch)
    );
    assert_eq!(
        copiable_values_for_object(&object, &changed, &rules),
        Err(CharacteristicError::FaceDefinitionMismatch)
    );

    let mut changed = catalog.clone();
    changed.abilities.clear();
    assert_eq!(
        copiable_ability_ids(&object, &changed, &rules),
        Err(CharacteristicError::UnknownAbility)
    );
    assert_eq!(
        copiable_values_for_object(&object, &changed, &rules),
        Err(CharacteristicError::UnknownAbility)
    );
}

#[test]
fn copied_face_down_and_mutated_abilities_keep_copiable_layer_order() {
    let (engine, original) = fixture();
    let catalog = engine.card_pack().catalog();
    let mut rules = CharacteristicRules::default();
    let printed = copiable_values_for_object(&original, catalog, &rules).unwrap();
    let mut copied = printed.clone();
    copied.abilities.clear();
    let mut object = original.clone();
    let Representation::CardLike(card) = &mut object.representation else {
        panic!("card");
    };
    card.copy = Some(Box::new(CopyState {
        copiable: copied,
        copied_from: ObjectReference::Live(original.id),
        creator: None,
        established_at: Timestamp(1),
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    }));
    assert!(
        copiable_ability_ids(&object, catalog, &rules)
            .unwrap()
            .is_empty()
    );
    let rule = RuleTag(991);
    let Representation::CardLike(card) = &mut object.representation else {
        panic!("card");
    };
    card.face.face_down = Some(rule);
    assert_eq!(
        copiable_ability_ids(&object, catalog, &rules),
        Err(CharacteristicError::UnknownFaceDownRule)
    );
    rules
        .register_face_down_values(rule, printed.clone())
        .unwrap();
    assert_eq!(
        copiable_ability_ids(&object, catalog, &rules)
            .unwrap()
            .as_ref(),
        printed.abilities.as_slice()
    );

    let mut object = original.clone();
    let Representation::CardLike(card) = &mut object.representation else {
        panic!("card");
    };
    let parts = Arc::new(vec![card.clone(), card.clone()]);
    let CardSubstrate::Components { arrangement, .. } = &mut card.substrate else {
        panic!("components");
    };
    *arrangement = ComponentArrangement::Mutated {
        parts,
        mutations: 1,
    };
    let ids = copiable_ability_ids(&object, catalog, &rules).unwrap();
    assert!(matches!(ids, Cow::Owned(_)));
    assert_eq!(ids.len(), printed.abilities.len() * 2);
    assert_eq!(
        ids.as_ref(),
        copiable_values_for_object(&object, catalog, &rules)
            .unwrap()
            .abilities
            .as_slice()
    );
}
