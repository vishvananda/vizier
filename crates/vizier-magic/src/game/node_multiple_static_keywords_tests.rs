//! A static contribution grants all of its printed keywords together.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{AbilityActivation, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

#[test]
fn attached_multiple_keywords_follow_their_shared_condition() {
    const HOST: &str = "00000000-0000-4000-8000-00000000f8e1";
    const BODY: &str = "00000000-0000-4000-8000-00000000f8e2";
    const AURA: &str = "00000000-0000-4000-8000-00000000f8e3";
    const GUARDED: &str = "00000000-0000-4000-8000-00000000f8e4";
    const LAND: &str = "00000000-0000-4000-8000-00000000f8e5";
    let host = serde_json::json!({"oracle_id":HOST,"name":"Host","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":""});
    let body = serde_json::json!({"oracle_id":BODY,"name":"Companion","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"1","toughness":"1","oracle_text":"{0}, Sacrifice this creature: Draw a card."});
    let aura = serde_json::json!({"oracle_id":AURA,"name":"Static Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +2/+2 and has trample and lifelink."});
    let guarded = serde_json::json!({"oracle_id":GUARDED,"name":"Guarded Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAs long as you control two or more creatures, enchanted creature has flying and vigilance."});
    let land = serde_json::json!({"oracle_id":LAND,"name":"Forest Probe","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""});
    let pack = node_fixture_pack(&format!("{host}\n{body}\n{aura}\n{guarded}\n{land}"));
    let cards = [HOST, BODY, AURA, GUARDED, LAND]
        .into_iter()
        .enumerate()
        .map(|(i, oracle)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(1),
            zone: if i == 4 {
                ZoneKind::Library
            } else {
                ZoneKind::Battlefield
            },
            tapped: false,
            plus_one_counters: 0,
            attached_to: if i == 2 || i == 3 { Some(0) } else { None },
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([134; 16]),
        [134; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let body = object_in(&engine, None, ZoneKind::Battlefield, BODY);
    let ids = ["Trample", "Lifelink", "Flying", "Vigilance"].map(|name| {
        engine
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for(name)
            .unwrap()
    });
    let characteristics = |engine: &MagicEngine| {
        let c = engine.current_characteristics(host).unwrap();
        (
            c.power.unwrap().get(),
            c.toughness.unwrap().get(),
            ids.map(|id| c.keywords.contains(&id)),
        )
    };
    assert_eq!(characteristics(&engine), (4, 4, [true, true, true, true]));
    assert_recipient_roots(&engine);
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: body,
                ability_ordinal: 0,
            },
        },
    );
    assert_eq!(characteristics(&engine), (4, 4, [true, true, false, false]));
    assert_recipient_roots(&engine);
}
