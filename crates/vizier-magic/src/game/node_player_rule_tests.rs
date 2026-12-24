//! Player restriction programs apply without duplicated effect metadata.
use super::test_support::{
    Driver, assert_recipient_roots, engine_with_cardpack_and_opening, move_to_zone,
    node_fixture_pack, object_in, play_land,
};
use crate::state::{ObjectRole, ZoneKind};
use crate::{CommandRejection, MagicCommand};
use vizier_core::{MatchId, PlayerId};

#[test]
fn node_additional_land_rule_applies_until_the_source_leaves() {
    const RULE: &str = "00000000-0000-4000-8000-00000000f821";
    const LAND: &str = "00000000-0000-4000-8000-00000000f822";
    let rule = serde_json::json!({"oracle_id":RULE,"name":"Extra Land Rule","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"You may play an additional land on each of your turns."});
    let land = serde_json::json!({"oracle_id":LAND,"name":"Plain Land","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""});
    let pack = node_fixture_pack(&format!("{rule}\n{land}"));
    let mut cards = vec![LAND; 39];
    cards.push(RULE);
    let mut engine =
        engine_with_cardpack_and_opening(MatchId([123; 16]), pack, &cards, &[LAND; 40], 7);
    let player = PlayerId(1);
    if !engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .iter()
        .any(|object| engine.card_definition(*object) == engine.pack.id_for_oracle(RULE))
    {
        let card = object_in(&engine, Some(player), ZoneKind::Library, RULE);
        move_to_zone(
            &mut engine,
            card,
            ZoneKind::Hand,
            Some(player),
            ObjectRole::ZoneCard,
            400,
        );
    }
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let card = object_in(&engine, Some(player), ZoneKind::Hand, RULE);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: card },
    );
    driver.resolve(&mut engine);
    play_land(&mut engine, &mut driver, player, LAND);
    play_land(&mut engine, &mut driver, player, LAND);
    let third = object_in(&engine, Some(player), ZoneKind::Hand, LAND);
    driver.rejected(
        &mut engine,
        player,
        MagicCommand::PlayLand { object: third },
        CommandRejection::LandLimit,
    );
    assert_recipient_roots(&engine);
    let source = object_in(&engine, None, ZoneKind::Battlefield, RULE);
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(player),
        ObjectRole::ZoneCard,
        401,
    );
    assert!(!engine.land_play_allowed(player));
    assert_recipient_roots(&engine);
}
