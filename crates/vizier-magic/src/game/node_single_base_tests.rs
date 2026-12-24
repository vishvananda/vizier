//! Single-axis layer-7b changes preserve the other base characteristic.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const POWER: &str = "00000000-0000-4000-8000-00000000cb61";
const TOUGHNESS: &str = "00000000-0000-4000-8000-00000000cb62";
const PUMP: &str = "00000000-0000-4000-8000-00000000cb63";
const SWITCH: &str = "00000000-0000-4000-8000-00000000cb64";
const CREATURE: &str = "00000000-0000-4000-8000-00000000cb65";

#[test]
fn single_base_axes_compose_with_counters_later_modifiers_and_switches() {
    let sources = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Base Power Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature has base power 1 until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Base Toughness Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature has base toughness 2 until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Pump Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature gets +2/+3 until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Switch Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Switch target creature's power and toughness until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Creature Witness","layout":"normal","type_line":"Creature — Bear","power":"3","toughness":"5","oracle_text":""}}"#
        ),
        POWER, TOUGHNESS, PUMP, SWITCH, CREATURE
    );
    let pack = node_fixture_pack(&sources);
    let place = |id, owner, zone, counters| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: counters,
        attached_to: None,
    };
    let cards = vec![
        place(POWER, A, ZoneKind::Hand, 0),
        place(TOUGHNESS, A, ZoneKind::Hand, 0),
        place(PUMP, A, ZoneKind::Hand, 0),
        place(SWITCH, A, ZoneKind::Hand, 0),
        place(CREATURE, A, ZoneKind::Battlefield, 1),
        place(CREATURE, A, ZoneKind::Library, 0),
        place(CREATURE, B, ZoneKind::Library, 0),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([126; 16]),
        [126; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let target = object_in(&engine, None, ZoneKind::Battlefield, CREATURE);
    let stats = |engine: &MagicEngine| {
        let c = engine.current_characteristics(target).unwrap();
        (c.power.unwrap().get(), c.toughness.unwrap().get())
    };
    assert_eq!(stats(&engine), (4, 6));
    for (id, expected) in [
        (POWER, (2, 6)),
        (TOUGHNESS, (2, 3)),
        (PUMP, (4, 6)),
        (SWITCH, (6, 4)),
    ] {
        let spell = object_in(&engine, Some(A), ZoneKind::Hand, id);
        driver.cast_target(&mut engine, A, spell, Target::Object(target));
        driver.resolve(&mut engine);
        assert_eq!(stats(&engine), expected);
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
    driver.finish_turn(&mut engine);
    assert_eq!(stats(&engine), (4, 6));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn base_axes_do_not_give_power_or_toughness_to_noncreature() {
    let sources = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Permanent Base Power Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target permanent has base power 1 until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Permanent Base Toughness Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target permanent has base toughness 2 until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Artifact Witness","layout":"normal","type_line":"Artifact","oracle_text":"{{T}}: Add {{C}}."}}"#
        ),
        POWER, TOUGHNESS, CREATURE
    );
    let pack = node_fixture_pack(&sources);
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        place(POWER, A, ZoneKind::Hand),
        place(TOUGHNESS, A, ZoneKind::Hand),
        place(CREATURE, A, ZoneKind::Battlefield),
        place(CREATURE, A, ZoneKind::Library),
        place(CREATURE, B, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([127; 16]),
        [127; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let target = object_in(&engine, None, ZoneKind::Battlefield, CREATURE);
    for id in [POWER, TOUGHNESS] {
        let spell = object_in(&engine, Some(A), ZoneKind::Hand, id);
        driver.cast_target(&mut engine, A, spell, Target::Object(target));
        driver.resolve(&mut engine);
        let current = engine.current_characteristics(target).unwrap();
        assert_eq!((current.power, current.toughness), (None, None));
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}
