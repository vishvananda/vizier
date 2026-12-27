use super::*;
use crate::state::{
    CopyState, DesignationOccurrenceId, ObjectReference, RegionScope, Representation, Timestamp,
    derive_copiable_values,
};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use std::sync::Arc;
use vizier_core::MatchId;

fn fixture() -> (MagicState, CardPack, Vec<ObjectId>) {
    let card = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009033",
        "name": "Generic Designated Creature", "layout": "normal",
        "type_line": "Legendary Creature", "power": "2", "toughness": "3",
        "oracle_text": ""
    });
    let pack = CardPack::from_json_lines(&format!("{card}\n")).unwrap();
    let definition = pack
        .catalog()
        .id_for_name("Generic Designated Creature")
        .unwrap();
    let engine = MagicEngine::new_puzzle(
        MatchId([93; 16]),
        [3; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: [PlayerId(1), PlayerId(2), PlayerId(1)]
                .into_iter()
                .map(|owner| PuzzleCard {
                    definition,
                    owner,
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let state = engine.state().clone();
    let owned = |player| {
        state
            .objects()
            .iter()
            .filter_map(|(id, object)| {
                let component = object.representation.card_like()?.components().first()?;
                (state.components.get(*component)?.owner
                    == crate::state::ComponentOwner::Player(player))
                .then_some(id)
            })
            .collect::<Vec<_>>()
    };
    let mut objects = owned(PlayerId(1));
    objects.insert(1, owned(PlayerId(2))[0]);
    (state, pack, objects)
}

fn designate(state: &mut MagicState, object: ObjectId, player: PlayerId) {
    let component = state
        .objects()
        .get(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .components()[0];
    let before = state.components.get(component).unwrap();
    assert!(
        plan_designation(
            before,
            PlayerId(player.0 + 10),
            DesignationOccurrenceId(1),
            Timestamp(0)
        )
        .is_none()
    );
    let after = plan_designation(
        before,
        player,
        DesignationOccurrenceId(u64::from(object.slot) + 1),
        Timestamp(0),
    )
    .unwrap();
    let changed = Arc::make_mut(&mut state.components)
        .get_mut(component)
        .unwrap();
    changed.designations = after;
    assert!(
        plan_designation(changed, player, DesignationOccurrenceId(999), Timestamp(99)).is_none()
    );
}

pub(crate) fn control_requires_own_designated_unphased_battlefield_card() {
    let (mut state, pack, objects) = fixture();
    let rules = CharacteristicRules::default();
    let holds = |state: &MagicState, player| {
        controls_own_commander(
            state,
            pack.catalog(),
            &rules,
            state.active_game_id(),
            player,
        )
        .unwrap()
    };
    assert!(
        !holds(&state, PlayerId(1)),
        "eligibility is not designation"
    );
    designate(&mut state, objects[1], PlayerId(2));
    let ObjectRole::Permanent(permanent) =
        &mut state.objects_mut().get_mut(objects[1]).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.base_controller = PlayerId(1);
    assert!(
        !holds(&state, PlayerId(1)),
        "stealing another player's commander does not satisfy lieutenant"
    );
    assert!(
        !holds(&state, PlayerId(2)),
        "owning a commander without controlling it does not suffice"
    );
    designate(&mut state, objects[0], PlayerId(1));
    assert!(holds(&state, PlayerId(1)));
    let ObjectRole::Permanent(permanent) =
        &mut state.objects_mut().get_mut(objects[0]).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.phased_out = true;
    assert!(
        !holds(&state, PlayerId(1)),
        "phased-out commanders are treated as absent"
    );
    let ObjectRole::Permanent(permanent) =
        &mut state.objects_mut().get_mut(objects[0]).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.phased_out = false;
    assert!(holds(&state, PlayerId(1)));
    let hand = state
        .instances
        .get(state.active_game_id())
        .unwrap()
        .regions
        .iter()
        .find_map(|(id, region)| {
            (region.kind == ZoneKind::Hand && region.scope == RegionScope::Player(PlayerId(1)))
                .then_some(id)
        })
        .unwrap();
    let object = state.objects_mut().get_mut(objects[0]).unwrap();
    object.location.region = hand;
    object.role = ObjectRole::ZoneCard;
    assert!(!holds(&state, PlayerId(1)));
    assert_eq!(
        commanders(&state, objects[0]),
        vec![PlayerId(1)],
        "identity persists off the battlefield"
    );
}

pub(crate) fn copying_a_commander_does_not_copy_its_designation() {
    let (mut state, pack, objects) = fixture();
    designate(&mut state, objects[0], PlayerId(1));
    let rules = CharacteristicRules::default();
    let copiable = derive_copiable_values(&state, pack.catalog(), &rules, objects[0]).unwrap();
    let Representation::CardLike(copy) = &mut state
        .objects_mut()
        .get_mut(objects[2])
        .unwrap()
        .representation
    else {
        panic!("card")
    };
    copy.copy = Some(Box::new(CopyState {
        copiable,
        copied_from: ObjectReference::Live(objects[0]),
        creator: None,
        established_at: Timestamp(1),
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    }));
    assert!(commanders(&state, objects[2]).is_empty());
    assert_eq!(commanders(&state, objects[0]), vec![PlayerId(1)]);
    let ObjectRole::Permanent(permanent) =
        &mut state.objects_mut().get_mut(objects[0]).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.base_controller = PlayerId(2);
    assert!(
        !controls_own_commander(
            &state,
            pack.catalog(),
            &rules,
            state.active_game_id(),
            PlayerId(1)
        )
        .unwrap(),
        "the remaining copy does not enable lieutenant"
    );
}
