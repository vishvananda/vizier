use crate::state::{
    CharacteristicRules, ObjectRole, ZoneKind, derive_characteristics, object_characteristic_count,
};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_content_magic::{CharacteristicCount, ManaColor};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn count_tracks_costs_instead_of_colors_and_filters_zone_controller_and_phasing() {
    let cards = [
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009001", "name":"Generic Mana Source", "layout":"normal", "mana_cost":"{2}{W}{W/U}{2/W}{W/P}", "type_line":"Creature", "power":"1", "toughness":"2", "oracle_text":""}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009002", "name":"Generic Green Cost", "layout":"normal", "mana_cost":"{7}{G}", "type_line":"Artifact", "oracle_text":"{T}: Add {G}."}),
    ];
    let pack = CardPack::from_json_lines(
        &cards
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let subject = pack
        .id_for_oracle("00000000-0000-4000-8000-000000009001")
        .unwrap();
    let other = pack
        .id_for_oracle("00000000-0000-4000-8000-000000009002")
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
        MatchId([93; 16]),
        [1; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                puzzle(subject, PlayerId(1), ZoneKind::Battlefield),
                puzzle(subject, PlayerId(2), ZoneKind::Battlefield),
                puzzle(subject, PlayerId(1), ZoneKind::Graveyard),
                puzzle(subject, PlayerId(2), ZoneKind::Graveyard),
                puzzle(subject, PlayerId(1), ZoneKind::Hand),
                puzzle(other, PlayerId(1), ZoneKind::Battlefield),
            ],
        },
    )
    .unwrap();
    let mut state = engine.state().clone();
    let catalog = engine.card_pack().catalog();
    let rules = CharacteristicRules::default();
    let source = state
        .objects()
        .iter()
        .find_map(|(id, obj)| {
            matches!(&obj.role,ObjectRole::Permanent(p) if p.base_controller == PlayerId(1))
                .then_some((id, obj))
                .filter(|(_, obj)| {
                    obj.representation
                        .card_like()
                        .and_then(crate::state::CardLikeRepresentation::card_definition)
                        == Some(subject)
                })
                .map(|(id, _)| id)
        })
        .unwrap();
    let opposing = state
        .objects()
        .iter()
        .find_map(|(id, obj)| {
            matches!(&obj.role,ObjectRole::Permanent(p) if p.base_controller == PlayerId(2))
                .then_some(id)
        })
        .unwrap();
    let count = |state: &crate::state::MagicState, selector| {
        object_characteristic_count(state, catalog, &rules, source, selector)
            .unwrap()
            .get()
    };
    assert_eq!(
        count(
            &state,
            CharacteristicCount::OwnManaSymbols(ManaColor::White)
        ),
        4
    );
    assert_eq!(
        count(&state, CharacteristicCount::OwnManaSymbols(ManaColor::Blue)),
        1
    );
    assert_eq!(
        count(
            &state,
            CharacteristicCount::OwnManaSymbols(ManaColor::Black)
        ),
        0
    );
    assert_eq!(
        count(
            &state,
            CharacteristicCount::ControllerGraveyardManaSymbols(ManaColor::White)
        ),
        4
    );
    assert_eq!(
        count(
            &state,
            CharacteristicCount::ControllerPermanentManaSymbols(ManaColor::White)
        ),
        4
    );
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(opposing).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.base_controller = PlayerId(1);
    assert_eq!(
        count(
            &state,
            CharacteristicCount::ControllerPermanentManaSymbols(ManaColor::White)
        ),
        8
    );
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(opposing).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    assert_eq!(
        count(
            &state,
            CharacteristicCount::ControllerPermanentManaSymbols(ManaColor::White)
        ),
        4
    );
    let own = derive_characteristics(&state, catalog, &rules, source).unwrap();
    assert_eq!(own.power.unwrap().get(), 1);
}
