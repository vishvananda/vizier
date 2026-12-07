use super::{CommandRejection, MagicCommand};
use crate::CardPack;
use crate::game::test_support::{
    Driver, engine_with_cardpack_and_opening, move_to_zone, object_in,
};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const MODAL: &str = "00000000-0000-4000-8000-00000000f401";
const SINGLE: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const TAPPED_FACE: &str = "00000000-0000-4000-8000-00000000f402";
const TAPPED_FACE_SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f402","name":"Generic Tapped Gate // Generic Open Gate","layout":"modal_dfc","card_faces":[{"name":"Generic Tapped Gate","type_line":"Land","oracle_text":"This land enters tapped.\n{T}: Add {G}.","produced_mana":["G"]},{"name":"Generic Open Gate","type_line":"Land","oracle_text":"{T}: Add {W}.","produced_mana":["W"]}]}"#;
const BACK_TAPPED: &str = "00000000-0000-4000-8000-00000000f403";
const BACK_CREATURE: &str = "00000000-0000-4000-8000-00000000f404";
const BACK_TAPPED_SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f403","name":"Generic Open Gate // Generic Tapped Gate","layout":"modal_dfc","card_faces":[{"name":"Generic Open Gate","type_line":"Land","oracle_text":"{T}: Add {G}.","produced_mana":["G"]},{"name":"Generic Tapped Gate","type_line":"Land","oracle_text":"This land enters tapped.\n{T}: Add {W}.","produced_mana":["W"]}]}"#;
fn pack() -> CardPack {
    CardPack::from_json_lines(&format!(
        "{}\n{}",
        include_str!("../../../../fixtures/cards/foundation-modal-dfc.jsonl"),
        include_str!("../../../../fixtures/cards/vertical-slice.jsonl"),
    ))
    .expect("card pack")
}

pub(super) fn back_face_play_retains_choice_on_battlefield_and_resets_after_departure() {
    let pack = pack();
    let mut engine =
        engine_with_cardpack_and_opening(MatchId([41; 16]), pack, &[MODAL], &[SINGLE], 1);
    let player = PlayerId(1);
    let hand = object_in(&engine, Some(player), ZoneKind::Hand, MODAL);
    let definition = engine
        .state()
        .objects()
        .get(hand)
        .and_then(|object| object.representation.card_like())
        .and_then(crate::state::CardLikeRepresentation::card_definition)
        .expect("modal definition");
    let faces = engine
        .card_pack()
        .catalog()
        .card(definition)
        .expect("card")
        .faces
        .clone();
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        player,
        MagicCommand::PlayBackFace { object: hand },
    );
    let permanent = object_in(&engine, None, ZoneKind::Battlefield, MODAL);
    let face = &engine
        .state()
        .objects()
        .get(permanent)
        .expect("permanent")
        .representation
        .card_like()
        .expect("card-like")
        .face;
    assert_eq!(face.face, faces[1]);
    driver.checkpoint(&engine);
    move_to_zone(
        &mut engine,
        permanent,
        ZoneKind::Graveyard,
        Some(player),
        ObjectRole::ZoneCard,
        3,
    );
    let graveyard = object_in(&engine, Some(player), ZoneKind::Graveyard, MODAL);
    let face = &engine
        .state()
        .objects()
        .get(graveyard)
        .expect("graveyard card")
        .representation
        .card_like()
        .expect("card-like")
        .face;
    assert_eq!(face.face, faces[0]);
}

pub(super) fn single_faced_land_cannot_be_played_as_a_back_face() {
    let pack = pack();
    let mut engine =
        engine_with_cardpack_and_opening(MatchId([42; 16]), pack, &[SINGLE], &[MODAL], 1);
    let player = PlayerId(1);
    let hand = object_in(&engine, Some(player), ZoneKind::Hand, SINGLE);
    let mut driver = Driver::new();
    driver.rejected(
        &mut engine,
        player,
        MagicCommand::PlayBackFace { object: hand },
        CommandRejection::NotLand,
    );
}

pub(super) fn selected_land_face_controls_its_entry_replacement() {
    let pack = CardPack::from_json_lines(&format!("{TAPPED_FACE_SOURCE}\n{BACK_TAPPED_SOURCE}"))
        .expect("modal tapped card pack");
    for (oracle, command, expected_tapped) in [
        (TAPPED_FACE, false, true),
        (TAPPED_FACE, true, false),
        (BACK_TAPPED, false, false),
        (BACK_TAPPED, true, true),
    ] {
        let mut engine = engine_with_cardpack_and_opening(
            MatchId([43; 16]),
            pack.clone(),
            &[oracle],
            &[oracle],
            1,
        );
        let hand = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
        Driver::new().commit(
            &mut engine,
            PlayerId(1),
            if command {
                MagicCommand::PlayBackFace { object: hand }
            } else {
                MagicCommand::PlayLand { object: hand }
            },
        );
        let permanent = object_in(&engine, None, ZoneKind::Battlefield, oracle);
        let ObjectRole::Permanent(role) = &engine.state().objects().get(permanent).unwrap().role
        else {
            panic!("modal land did not enter battlefield");
        };
        assert_eq!(role.tapped, expected_tapped, "{oracle} back={command}");
    }
}

pub(super) fn back_creature_cast_uses_selected_face_on_stack_and_entry() {
    let mut engine =
        engine_with_cardpack_and_opening(MatchId([44; 16]), pack(), &[BACK_CREATURE], &[SINGLE], 1);
    let player = PlayerId(1);
    let hand = object_in(&engine, Some(player), ZoneKind::Hand, BACK_CREATURE);
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        player,
        MagicCommand::PlayBackFace { object: hand },
    );
    let spell = object_in(&engine, None, ZoneKind::Stack, BACK_CREATURE);
    let back_face = engine
        .state()
        .objects()
        .get(spell)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .face
        .face;
    let definition = engine.card_definition(spell).unwrap();
    assert_eq!(
        Some(back_face),
        engine.card_pack().modal_back_face(definition)
    );
    driver.resolve(&mut engine);
    let permanent = object_in(&engine, None, ZoneKind::Battlefield, BACK_CREATURE);
    let ObjectRole::Permanent(role) = &engine.state().objects().get(permanent).unwrap().role else {
        panic!("back creature did not enter battlefield");
    };
    assert!(role.tapped);
}
