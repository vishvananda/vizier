use crate::state::{CharacteristicRules, ObjectRole, ZoneKind, object_characteristic_count};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_content_magic::CharacteristicCount;
use vizier_core::{MatchId, PlayerId};

pub(crate) fn graveyard_card_count_follows_the_source_controller() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000004101",
        "name": "Generic Graveyard Counter",
        "layout": "normal",
        "type_line": "Creature",
        "power": "2",
        "toughness": "2",
    })
    .to_string();
    let filler = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000004102",
        "name": "Generic Graveyard Card",
        "layout": "normal",
        "type_line": "Artifact Creature",
        "power": "1",
        "toughness": "1",
    })
    .to_string();
    let pack = CardPack::from_json_lines(&format!("{source}\n{filler}")).unwrap();
    let source_definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000004101")
        .unwrap();
    let filler_definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000004102")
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
        MatchId([85; 16]),
        [1; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                puzzle(source_definition, PlayerId(1), ZoneKind::Battlefield),
                puzzle(source_definition, PlayerId(2), ZoneKind::Battlefield),
                puzzle(filler_definition, PlayerId(1), ZoneKind::Graveyard),
                puzzle(filler_definition, PlayerId(1), ZoneKind::Graveyard),
                puzzle(filler_definition, PlayerId(2), ZoneKind::Graveyard),
            ],
        },
    )
    .unwrap();
    let mut state = engine.state().clone();
    let source_for = |controller| {
        state
            .objects()
            .iter()
            .find_map(|(id, object)| {
                (object
                    .representation
                    .card_like()
                    .and_then(crate::state::CardLikeRepresentation::card_definition)
                    == Some(source_definition)
                    && matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.base_controller == controller))
                .then_some(id)
            })
            .unwrap()
    };
    let source_a = source_for(PlayerId(1));
    let source_b = source_for(PlayerId(2));
    let rules = CharacteristicRules::default();
    let catalog = engine.card_pack().catalog();
    assert_eq!(
        object_characteristic_count(
            &state,
            catalog,
            &rules,
            source_a,
            CharacteristicCount::SourceControllerGraveyardCards,
        )
        .unwrap()
        .get(),
        2
    );
    assert_eq!(
        object_characteristic_count(
            &state,
            catalog,
            &rules,
            source_b,
            CharacteristicCount::SourceControllerGraveyardCards,
        )
        .unwrap()
        .get(),
        1
    );
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(source_b).unwrap().role
    else {
        panic!("source is a permanent");
    };
    permanent.base_controller = PlayerId(1);
    assert_eq!(
        object_characteristic_count(
            &state,
            catalog,
            &rules,
            source_b,
            CharacteristicCount::SourceControllerGraveyardCards,
        )
        .unwrap()
        .get(),
        2
    );
}
