//! Changeling applies in every zone without adding noncreature subtypes.
use super::test_support::{assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

#[test]
fn changeling_has_every_creature_type_in_public_and_hidden_zones() {
    const SOURCE: &str = "00000000-0000-4000-8000-00000000f8d1";
    const OTHER: &str = "00000000-0000-4000-8000-00000000f8d2";
    const LAND: &str = "00000000-0000-4000-8000-00000000f8d3";
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Type Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Shapeshifter","power":"2","toughness":"2","oracle_text":"Changeling (This card is every creature type.)","keywords":["Changeling"]});
    let other = serde_json::json!({"oracle_id":OTHER,"name":"Human Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":""});
    let land = serde_json::json!({"oracle_id":LAND,"name":"Forest Probe","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""});
    let pack = node_fixture_pack(&format!("{source}\n{other}\n{land}"));
    let card = |oracle, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card(SOURCE, ZoneKind::Battlefield),
        card(SOURCE, ZoneKind::Hand),
        card(SOURCE, ZoneKind::Graveyard),
        card(OTHER, ZoneKind::Battlefield),
        card(LAND, ZoneKind::Battlefield),
    ];
    let engine = MagicEngine::new_puzzle(
        MatchId([133; 16]),
        [133; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let registries = &engine.card_pack().catalog().registries;
    let human = registries.subtypes.id_for("Human").unwrap();
    let goblin = registries.subtypes.id_for("Goblin").unwrap();
    let dragon = registries.subtypes.id_for("Dragon").unwrap();
    let forest = registries.subtypes.id_for("Forest").unwrap();
    for (owner, zone) in [
        (None, ZoneKind::Battlefield),
        (Some(PlayerId(1)), ZoneKind::Hand),
        (Some(PlayerId(1)), ZoneKind::Graveyard),
    ] {
        let id = object_in(&engine, owner, zone, SOURCE);
        let types = engine
            .current_characteristics(id)
            .unwrap()
            .type_line
            .subtypes;
        assert!(types.contains(&human) && types.contains(&goblin) && types.contains(&dragon));
        assert!(!types.contains(&forest));
    }
    let plain = object_in(&engine, None, ZoneKind::Battlefield, OTHER);
    let types = engine
        .current_characteristics(plain)
        .unwrap()
        .type_line
        .subtypes;
    assert!(types.contains(&human));
    assert!(!types.contains(&goblin));
    assert_recipient_roots(&engine);
}
