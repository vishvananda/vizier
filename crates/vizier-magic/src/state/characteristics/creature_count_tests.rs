use crate::state::{
    CharacteristicRules, ObjectRole, ZoneKind, derive_characteristics, object_characteristic_count,
};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_content_magic::CharacteristicCount;
use vizier_core::{MatchId, PlayerId};

pub(crate) fn creature_count_uses_current_control_phasing_and_owner_outside_battlefield() {
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000004001", "name":"Generic Creature Counter", "layout":"normal", "type_line":"Creature", "power":"*", "toughness":"*", "oracle_text":"Generic Creature Counter's power and toughness are each equal to the number of creatures you control."}).to_string();
    let creature = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000004002", "name":"Generic Wall", "layout":"normal", "type_line":"Artifact Creature — Wall", "power":"1", "toughness":"4", "oracle_text":""}).to_string();
    let pack = CardPack::from_json_lines(&format!("{source}\n{creature}")).unwrap();
    let subject_definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000004001")
        .unwrap();
    let creature_definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000004002")
        .unwrap();
    let puzzle = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let engine = MagicEngine::new_puzzle(
        MatchId([84; 16]),
        [1; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                puzzle(subject_definition, PlayerId(1), ZoneKind::Battlefield),
                puzzle(creature_definition, PlayerId(1), ZoneKind::Battlefield),
                puzzle(subject_definition, PlayerId(1), ZoneKind::Hand),
                puzzle(creature_definition, PlayerId(2), ZoneKind::Battlefield),
                puzzle(creature_definition, PlayerId(1), ZoneKind::Graveyard),
            ],
        },
    )
    .unwrap();
    let mut state = engine.state().clone();
    let subject = state
        .objects()
        .iter()
        .find_map(|(id, obj)| {
            (obj.representation
                .card_like()
                .and_then(crate::state::CardLikeRepresentation::card_definition)
                == Some(subject_definition)
                && matches!(obj.role, ObjectRole::Permanent(_)))
            .then_some(id)
        })
        .unwrap();
    let opposing_creature = state
        .objects()
        .iter()
        .find_map(|(id, obj)| {
            (obj.representation
                .card_like()
                .and_then(crate::state::CardLikeRepresentation::card_definition)
                == Some(creature_definition)
                && matches!(&obj.role, ObjectRole::Permanent(permanent) if permanent.base_controller == PlayerId(2)))
            .then_some(id)
        })
        .unwrap();
    let rules = CharacteristicRules::default();
    let catalog = engine.card_pack().catalog();
    let count = |state: &crate::state::MagicState| {
        object_characteristic_count(
            state,
            catalog,
            &rules,
            subject,
            CharacteristicCount::SourceControllerCreatures,
        )
        .unwrap()
        .get()
    };
    assert_eq!(count(&state), 2); // Includes the source and a controlled Wall.
    let current = derive_characteristics(&state, catalog, &rules, subject).unwrap();
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        (2, 2)
    );
    let ObjectRole::Permanent(permanent) =
        &mut state.objects_mut().get_mut(opposing_creature).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.base_controller = PlayerId(1);
    assert_eq!(count(&state), 3); // Ownership remains with player two.
    let ObjectRole::Permanent(permanent) =
        &mut state.objects_mut().get_mut(opposing_creature).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    assert_eq!(count(&state), 2);
    let ObjectRole::Permanent(permanent) =
        &mut state.objects_mut().get_mut(opposing_creature).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = false;
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(subject).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.base_controller = PlayerId(2);
    assert_eq!(count(&state), 1); // Only the source is controlled by player two now.
    let in_hand = state
        .objects()
        .iter()
        .find_map(|(id, object)| {
            (object
                .representation
                .card_like()
                .and_then(crate::state::CardLikeRepresentation::card_definition)
                == Some(subject_definition)
                && !matches!(object.role, ObjectRole::Permanent(_)))
            .then_some(id)
        })
        .unwrap();
    let current = derive_characteristics(&state, catalog, &rules, in_hand).unwrap();
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        (2, 2)
    );
    let current = derive_characteristics(&state, catalog, &rules, subject).unwrap();
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        (1, 1)
    );
}
