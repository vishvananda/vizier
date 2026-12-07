use crate::state::{CharacteristicRules, ObjectRole, ZoneKind, derive_characteristics};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn subtype_count_uses_current_control_and_excludes_self_graveyard_and_phasing() {
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000004001", "name":"Generic Counted Rat", "layout":"normal", "type_line":"Creature — Rat", "power":"1", "toughness":"2", "oracle_text":"This creature gets +2/+3 for each other Rat you control."}).to_string();
    let artifact = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000004002", "name":"Generic Kindred Rat", "layout":"normal", "type_line":"Kindred Artifact — Rat", "oracle_text":"{T}: Add {C}."}).to_string();
    let pack = CardPack::from_json_lines(&format!("{source}\n{artifact}")).unwrap();
    let subject_definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000004001")
        .unwrap();
    let artifact_definition = pack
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
                puzzle(artifact_definition, PlayerId(2), ZoneKind::Battlefield),
                puzzle(artifact_definition, PlayerId(1), ZoneKind::Graveyard),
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
                == Some(subject_definition))
            .then_some(id)
        })
        .unwrap();
    let opposing_artifact = state
        .objects()
        .iter()
        .find_map(|(id, obj)| {
            (obj.representation
                .card_like()
                .and_then(crate::state::CardLikeRepresentation::card_definition)
                == Some(artifact_definition)
                && matches!(obj.role, ObjectRole::Permanent(_)))
            .then_some(id)
        })
        .unwrap();
    let rules = CharacteristicRules::default();
    let catalog = engine.card_pack().catalog();
    let count = |state: &crate::state::MagicState| {
        super::count(state, catalog, &rules, subject, "Rat")
            .unwrap()
            .get()
    };
    assert_eq!(count(&state), 0); // The source, enemy and graveyard Rat do not count.
    let current = derive_characteristics(&state, catalog, &rules, subject).unwrap();
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        (1, 2)
    );
    let ObjectRole::Permanent(permanent) =
        &mut state.objects_mut().get_mut(opposing_artifact).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.base_controller = PlayerId(1);
    assert_eq!(count(&state), 1); // Ownership remains with player two.
    let ObjectRole::Permanent(permanent) =
        &mut state.objects_mut().get_mut(opposing_artifact).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    assert_eq!(count(&state), 0);
    let ObjectRole::Permanent(permanent) =
        &mut state.objects_mut().get_mut(opposing_artifact).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = false;
    let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(subject).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.base_controller = PlayerId(2);
    assert_eq!(count(&state), 0); // The other Rat is now controlled by the opponent.
}
