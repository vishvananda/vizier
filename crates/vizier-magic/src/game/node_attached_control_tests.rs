//! An Aura controls only its attached host while it remains attached.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{AbilityActivation, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

#[test]
fn control_follows_the_aura_and_ends_when_it_leaves() {
    const HOST: &str = "00000000-0000-4000-8000-00000000f8f1";
    const OTHER: &str = "00000000-0000-4000-8000-00000000f8f2";
    const AURA: &str = "00000000-0000-4000-8000-00000000f8f3";
    const LAND: &str = "00000000-0000-4000-8000-00000000f8f4";
    let host = serde_json::json!({"oracle_id":HOST,"name":"Host","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":""});
    let other = serde_json::json!({"oracle_id":OTHER,"name":"Other","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":""});
    let aura = serde_json::json!({"oracle_id":AURA,"name":"Control Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nYou control enchanted creature.\n{0}, Sacrifice this enchantment: Draw a card."});
    let land = serde_json::json!({"oracle_id":LAND,"name":"Forest Probe","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""});
    let pack = node_fixture_pack(&format!("{host}\n{other}\n{aura}\n{land}"));
    let cards = [HOST, OTHER, AURA, LAND]
        .into_iter()
        .enumerate()
        .map(|(i, oracle)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: if i < 2 { PlayerId(2) } else { PlayerId(1) },
            zone: if i == 3 {
                ZoneKind::Library
            } else {
                ZoneKind::Battlefield
            },
            tapped: false,
            plus_one_counters: 0,
            attached_to: if i == 2 { Some(0) } else { None },
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([135; 16]),
        [135; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let other = object_in(&engine, None, ZoneKind::Battlefield, OTHER);
    let aura = object_in(&engine, None, ZoneKind::Battlefield, AURA);
    let controller =
        |engine: &MagicEngine, id| engine.current_characteristics(id).unwrap().controller;
    assert_eq!(controller(&engine, host), Some(PlayerId(1)));
    assert_eq!(controller(&engine, other), Some(PlayerId(2)));
    assert_recipient_roots(&engine);
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: aura,
                ability_ordinal: 2,
            },
        },
    );
    assert_eq!(controller(&engine, host), Some(PlayerId(2)));
    assert_eq!(controller(&engine, other), Some(PlayerId(2)));
    assert_recipient_roots(&engine);
}

#[test]
fn unrestricted_aura_controls_an_artifact_until_it_leaves() {
    const HOST: &str = "00000000-0000-4000-8000-00000000f8f5";
    const AURA: &str = "00000000-0000-4000-8000-00000000f8f6";
    const LAND: &str = "00000000-0000-4000-8000-00000000f8f7";
    let host = serde_json::json!({"oracle_id":HOST,"name":"Artifact Host","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"Indestructible"});
    let aura = serde_json::json!({"oracle_id":AURA,"name":"Control Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant permanent\nYou control enchanted permanent.\n{0}, Sacrifice this enchantment: Draw a card."});
    let land = serde_json::json!({"oracle_id":LAND,"name":"Forest Probe","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""});
    let pack = node_fixture_pack(&format!("{host}\n{aura}\n{land}"));
    let cards = [HOST, AURA, LAND]
        .into_iter()
        .enumerate()
        .map(|(i, oracle)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: if i == 0 { PlayerId(2) } else { PlayerId(1) },
            zone: if i == 2 {
                ZoneKind::Library
            } else {
                ZoneKind::Battlefield
            },
            tapped: false,
            plus_one_counters: 0,
            attached_to: if i == 1 { Some(0) } else { None },
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([136; 16]),
        [136; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let aura = object_in(&engine, None, ZoneKind::Battlefield, AURA);
    let controller =
        |engine: &MagicEngine| engine.current_characteristics(host).unwrap().controller;
    assert_eq!(controller(&engine), Some(PlayerId(1)));
    assert_recipient_roots(&engine);
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: aura,
                ability_ordinal: 2,
            },
        },
    );
    assert_eq!(controller(&engine), Some(PlayerId(2)));
    assert_recipient_roots(&engine);
}

#[test]
fn temporary_control_outlives_its_spell_and_expires_at_end_of_turn() {
    control_after_cleanup(
        "Gain control of target creature until end of turn.",
        [PlayerId(2); 3],
    );
}

#[test]
fn indefinite_control_outlives_the_resolving_spell_and_cleanup() {
    control_after_cleanup("Gain control of target creature.", [PlayerId(1); 3]);
}

#[test]
fn control_until_your_next_turn_expires_only_on_the_casters_turn() {
    control_after_cleanup(
        "Gain control of target creature until your next turn.",
        [PlayerId(1), PlayerId(2), PlayerId(2)],
    );
}

#[test]
fn control_through_next_turn_ends_at_the_casters_next_cleanup() {
    control_after_cleanup(
        "Gain control of target creature until the end of your next turn.",
        [PlayerId(1), PlayerId(1), PlayerId(2)],
    );
}

fn control_after_cleanup(text: &str, expected: [PlayerId; 3]) {
    const SPELL: &str = "00000000-0000-4000-8000-00000000f8f8";
    const HOST: &str = "00000000-0000-4000-8000-00000000f8f9";
    let spell = serde_json::json!({"oracle_id":SPELL,"name":"Borrow Probe","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":text});
    let host = serde_json::json!({"oracle_id":HOST,"name":"Host","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":""});
    let pack = node_fixture_pack(&format!("{spell}\n{host}"));
    let cards = [
        (SPELL, PlayerId(1), ZoneKind::Hand),
        (HOST, PlayerId(2), ZoneKind::Battlefield),
        (HOST, PlayerId(1), ZoneKind::Library),
        (HOST, PlayerId(2), ZoneKind::Library),
        (HOST, PlayerId(2), ZoneKind::Library),
    ]
    .into_iter()
    .map(|(oracle, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([137; 16]),
        [137; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
    let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    assert_eq!(engine.controller(host), Some(PlayerId(2)));
    driver.cast_target(&mut engine, PlayerId(1), spell, crate::Target::Object(host));
    driver.resolve(&mut engine);
    assert_eq!(engine.controller(host), Some(PlayerId(1)));
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .iter()
            .any(
                |object| engine.card_definition(*object) == engine.card_pack().id_for_oracle(SPELL)
            )
    );
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    for controller in expected {
        driver.finish_turn(&mut engine);
        assert_eq!(engine.controller(host), Some(controller));
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}
