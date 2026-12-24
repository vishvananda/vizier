//! Characteristic-defining counts follow the controller in every zone.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{AbilityActivation, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

#[test]
fn creature_count_cda_updates_on_battlefield_in_hand_and_in_graveyard() {
    const SOURCE: &str = "00000000-0000-4000-8000-00000000f8b1";
    const BODY: &str = "00000000-0000-4000-8000-00000000f8b2";
    const FILLER: &str = "00000000-0000-4000-8000-00000000f8b3";
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Count Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"*","toughness":"*","oracle_text":"Count Probe's power and toughness are each equal to the number of creatures you control."});
    let body = serde_json::json!({"oracle_id":BODY,"name":"Sacrifice Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"1","toughness":"1","oracle_text":"{0}, Sacrifice this creature: Draw a card."});
    let filler = serde_json::json!({"oracle_id":FILLER,"name":"Filler","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""});
    let pack = node_fixture_pack(&format!("{source}\n{body}\n{filler}"));
    let card = |oracle, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card(SOURCE, PlayerId(1), ZoneKind::Battlefield),
        card(BODY, PlayerId(1), ZoneKind::Battlefield),
        card(BODY, PlayerId(2), ZoneKind::Battlefield),
        card(SOURCE, PlayerId(1), ZoneKind::Hand),
        card(SOURCE, PlayerId(1), ZoneKind::Graveyard),
        card(FILLER, PlayerId(1), ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([131; 16]),
        [131; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let battlefield = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let hand = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SOURCE);
    let graveyard = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, SOURCE);
    let body = object_in(&engine, None, ZoneKind::Battlefield, BODY);
    let stats = |engine: &MagicEngine, id| {
        let c = engine.current_characteristics(id).unwrap();
        (c.power.unwrap().get(), c.toughness.unwrap().get())
    };
    for id in [battlefield, hand, graveyard] {
        assert_eq!(stats(&engine, id), (2, 2));
    }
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
    for id in [battlefield, hand, graveyard] {
        assert_eq!(stats(&engine, id), (1, 1));
    }
    assert_recipient_roots(&engine);
}

#[test]
fn own_graveyard_count_uses_owner_for_cards_outside_the_battlefield() {
    const SOURCE: &str = "00000000-0000-4000-8000-00000000f8c1";
    const BODY: &str = "00000000-0000-4000-8000-00000000f8c2";
    const FILLER: &str = "00000000-0000-4000-8000-00000000f8c3";
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Grave Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"*","toughness":"*","oracle_text":"Grave Probe's power and toughness are each equal to the number of creature cards in your graveyard."});
    let body = serde_json::json!({"oracle_id":BODY,"name":"Sacrifice Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"1","toughness":"1","oracle_text":"{0}, Sacrifice this creature: Draw a card."});
    let filler = serde_json::json!({"oracle_id":FILLER,"name":"Filler","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""});
    let pack = node_fixture_pack(&format!("{source}\n{body}\n{filler}"));
    let card = |oracle, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card(SOURCE, PlayerId(1), ZoneKind::Battlefield),
        card(BODY, PlayerId(1), ZoneKind::Battlefield),
        card(SOURCE, PlayerId(1), ZoneKind::Hand),
        card(SOURCE, PlayerId(1), ZoneKind::Graveyard),
        card(BODY, PlayerId(1), ZoneKind::Graveyard),
        card(BODY, PlayerId(2), ZoneKind::Graveyard),
        card(FILLER, PlayerId(1), ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([132; 16]),
        [132; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let battlefield = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let hand = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SOURCE);
    let graveyard = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, SOURCE);
    let body = object_in(&engine, None, ZoneKind::Battlefield, BODY);
    let stats = |engine: &MagicEngine, id| {
        let c = engine.current_characteristics(id).unwrap();
        (c.power.unwrap().get(), c.toughness.unwrap().get())
    };
    for id in [battlefield, hand, graveyard] {
        assert_eq!(stats(&engine, id), (2, 2));
    }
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
    for id in [battlefield, hand, graveyard] {
        assert_eq!(stats(&engine, id), (3, 3));
    }
    assert_recipient_roots(&engine);
}
