use crate::state::{CharacteristicRules, ObjectRole, ZoneKind, derive_characteristics};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn living_metal_turn_guard_uses_control_without_recursing_into_its_type_layer() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a165","name":"Generic Living Metal Vehicle","layout":"normal","type_line":"Artifact — Vehicle","oracle_text":"Living metal","keywords":["Living metal"],"power":"3","toughness":"4"}"#;
    let pack = CardPack::from_json_lines(source).unwrap();
    let definition = pack
        .id_for_oracle("00000000-0000-4000-8000-00000000a165")
        .unwrap();
    let card = |owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let engine = MagicEngine::new_puzzle(
        MatchId([16; 16]),
        [16; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                card(PlayerId(1), ZoneKind::Battlefield),
                card(PlayerId(2), ZoneKind::Battlefield),
                card(PlayerId(1), ZoneKind::Hand),
            ],
        },
    )
    .unwrap();
    let mut state = engine.state().clone();
    let catalog = engine.card_pack().catalog();
    let creature = catalog.registries.card_types.id_for("Creature").unwrap();
    let rules = CharacteristicRules::default();
    let mut active = None;
    let mut opposing = None;
    for (id, object) in state.objects().iter() {
        let current = derive_characteristics(&state, catalog, &rules, id).unwrap();
        let expected = match &object.role {
            ObjectRole::Permanent(permanent) => {
                if permanent.base_controller == PlayerId(1) {
                    active = Some(id);
                    true
                } else {
                    opposing = Some(id);
                    false
                }
            }
            _ => false,
        };
        assert_eq!(current.type_line.card_types.contains(&creature), expected);
    }
    for (object, controller, expected) in [
        (active.unwrap(), PlayerId(2), false),
        (opposing.unwrap(), PlayerId(1), true),
    ] {
        let ObjectRole::Permanent(permanent) =
            &mut state.objects_mut().get_mut(object).unwrap().role
        else {
            panic!("permanent");
        };
        permanent.base_controller = controller;
        let current = derive_characteristics(&state, catalog, &rules, object).unwrap();
        assert_eq!(current.controller, Some(controller));
        assert_eq!(current.type_line.card_types.contains(&creature), expected);
    }
}
