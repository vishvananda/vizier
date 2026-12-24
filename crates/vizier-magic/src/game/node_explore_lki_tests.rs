//! An exploring creature's controller is read from last-known information (rule 701.44a).
use super::test_support::{
    Driver, assert_recipient_roots, engine_with_cardpack_and_opening, move_to_zone,
    node_fixture_pack, object_in,
};
use crate::MagicCommand;
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SCOUT: &str = "00000000-0000-4000-8000-00000000f851";
const LAND: &str = "00000000-0000-4000-8000-00000000f852";

#[test]
fn departed_explorer_uses_its_last_controller_library() {
    let scout = serde_json::json!({"oracle_id":SCOUT,"name":"Last Explorer","layout":"normal","mana_cost":"{0}","type_line":"Creature — Merfolk Scout","power":"1","toughness":"2","oracle_text":"When this creature enters, it explores.","keywords":["Explore"]});
    let land = serde_json::json!({"oracle_id":LAND,"name":"Last Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""});
    let pack = node_fixture_pack(&format!("{scout}\n{land}"));
    let mut engine =
        engine_with_cardpack_and_opening(MatchId([125; 16]), pack, &[SCOUT; 40], &[LAND; 40], 1);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SCOUT);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: card },
    );
    let _ = driver.pass_holder(&mut engine);
    let _ = driver.pass_holder(&mut engine);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SCOUT);
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(source).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.base_controller = PlayerId(2);
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        7,
    );
    let hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))
        .len();
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))
            .len(),
        hand + 1
    );
    assert_recipient_roots(&engine);
}
