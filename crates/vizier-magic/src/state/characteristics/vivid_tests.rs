use super::*;
use crate::state::{ObjectRole, ZoneKind};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_content_magic::{CharacteristicCount, ManaColor};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn vivid_colors_use_current_controller_and_ignore_phased_or_nonpermanent_objects() {
    let definitions = [
        (
            "00000000-0000-4000-8000-000000005101",
            "Generic Vivid Subject",
            "Creature",
            "Vivid — Generic Vivid Subject's power is equal to the number of colors among permanents you control.",
            vec![],
        ),
        (
            "00000000-0000-4000-8000-000000005102",
            "Generic Colored Permanent",
            "Artifact",
            "{T}: Add {C}.",
            vec!["W", "U", "B", "R", "G"],
        ),
    ];
    let source = definitions.iter().map(|(id, name, types, text, colors)| {
        let mut card = serde_json::json!({"oracle_id":id,"name":name,"layout":"normal","type_line":types,"oracle_text":text,"colors":colors});
        if *types == "Creature" { card["power"] = "*".into(); card["toughness"] = "4".into(); }
        card.to_string()
    }).collect::<Vec<_>>().join("\n");
    let pack = CardPack::from_json_lines(&source).unwrap();
    let subject_definition = pack.id_for_oracle(definitions[0].0).unwrap();
    let colored_definition = pack.id_for_oracle(definitions[1].0).unwrap();
    let card = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let engine = MagicEngine::new_puzzle(
        MatchId([108; 16]),
        [1; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                card(subject_definition, PlayerId(1), ZoneKind::Battlefield),
                card(colored_definition, PlayerId(2), ZoneKind::Battlefield),
                card(colored_definition, PlayerId(1), ZoneKind::Graveyard),
                card(colored_definition, PlayerId(1), ZoneKind::Hand),
            ],
        },
    )
    .unwrap();
    let mut state = engine.state().clone();
    let subject = state
        .objects()
        .iter()
        .find_map(|(id, object)| {
            (object
                .representation
                .card_like()
                .and_then(crate::state::CardLikeRepresentation::card_definition)
                == Some(subject_definition))
            .then_some(id)
        })
        .unwrap();
    let foreign = state
        .objects()
        .iter()
        .find_map(|(id, object)| {
            (object
                .representation
                .card_like()
                .and_then(crate::state::CardLikeRepresentation::card_definition)
                == Some(colored_definition)
                && matches!(object.role, ObjectRole::Permanent(_)))
            .then_some(id)
        })
        .unwrap();
    let rules = CharacteristicRules::default();
    let catalog = engine.card_pack().catalog();
    let colors = |state: &MagicState| colors_for_source(state, catalog, &rules, subject).unwrap();
    assert_eq!(colors(&state).bits(), 0);
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(foreign).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.base_controller = PlayerId(1);
    assert_eq!(colors(&state).bits().count_ones(), 5);
    for color in ManaColor::ALL {
        assert!(colors(&state).contains(color));
        assert_eq!(
            super::super::object_characteristic_count(
                &state,
                catalog,
                &rules,
                subject,
                CharacteristicCount::SourceControllerColor(color)
            )
            .unwrap()
            .get(),
            1
        );
    }
    assert!(!colors(&state).contains(ManaColor::Colorless));
    let current = super::super::derive_characteristics(&state, catalog, &rules, subject).unwrap();
    assert_eq!(current.power.unwrap().get(), 5);
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(foreign).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    assert_eq!(colors(&state).bits(), 0);
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(foreign).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = false;
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(subject).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.base_controller = PlayerId(2);
    assert_eq!(colors(&state).bits(), 0);
}
