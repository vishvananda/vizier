//! Live type and controller changes must invalidate Virtuous's count.
use crate::state::{CharacteristicRules, ObjectRole, ZoneKind, object_characteristic_count};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_content_magic::CharacteristicCount;
use vizier_core::{MatchId, PlayerId};

pub(crate) fn enchantment_count_tracks_control_and_phasing_without_counting_other_zones() {
    let sources = [("Generic Count Source", "Enchantment Creature"), ("Generic Enchantment", "Enchantment"), ("Generic Artifact", "Artifact")]
        .into_iter().enumerate().map(|(i, (name, types))| serde_json::json!({
            "oracle_id":format!("00000000-0000-4000-8000-{:012}", 8810+i),
            "name":name, "layout":"normal", "type_line":types, "oracle_text":if types.contains("Creature") { "" } else { "{T}: Add {C}." }, "power":"2", "toughness":"3",
        }).to_string()).collect::<Vec<_>>().join("\n");
    let pack = CardPack::from_json_lines(&sources).unwrap();
    let ids = (8810..8813)
        .map(|i| {
            pack.id_for_oracle(&format!("00000000-0000-4000-8000-{i:012}"))
                .unwrap()
        })
        .collect::<Vec<_>>();
    let card = |index: usize, owner, zone| PuzzleCard {
        definition: ids[index],
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let engine = MagicEngine::new_puzzle(
        MatchId([88; 16]),
        [3; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                card(0, PlayerId(1), ZoneKind::Battlefield),
                card(1, PlayerId(2), ZoneKind::Battlefield),
                card(1, PlayerId(1), ZoneKind::Graveyard),
                card(1, PlayerId(1), ZoneKind::Hand),
                card(2, PlayerId(1), ZoneKind::Battlefield),
            ],
        },
    )
    .unwrap();
    let mut state = engine.state().clone();
    let find = |definition| {
        state
            .objects()
            .iter()
            .find_map(|(id, object)| {
                (object
                    .representation
                    .card_like()
                    .and_then(crate::state::CardLikeRepresentation::card_definition)
                    == Some(definition)
                    && matches!(object.role, ObjectRole::Permanent(_)))
                .then_some(id)
            })
            .unwrap()
    };
    let subject = find(ids[0]);
    let other = find(ids[1]);
    let count = |state: &crate::state::MagicState| {
        object_characteristic_count(
            state,
            engine.card_pack().catalog(),
            &CharacteristicRules::default(),
            subject,
            CharacteristicCount::SourceControllerEnchantments,
        )
        .unwrap()
        .get()
    };
    assert_eq!(
        count(&state),
        1,
        "the source counts itself; artifacts, hand, graveyard and opposing enchantments do not"
    );
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(other).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.base_controller = PlayerId(1);
    assert_eq!(
        count(&state),
        2,
        "current control matters rather than ownership"
    );
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(other).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    assert_eq!(count(&state), 1, "phased-out enchantments do not count");
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(other).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = false;
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(subject).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.base_controller = PlayerId(2);
    assert_eq!(count(&state), 1, "the source controller is read live too");
}
