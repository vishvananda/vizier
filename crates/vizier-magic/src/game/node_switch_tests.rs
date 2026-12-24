//! A switch observes all earlier P/T sublayers, regardless of timestamps.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SWITCH: &str = "00000000-0000-4000-8000-00000000ca71";
const PUMP: &str = "00000000-0000-4000-8000-00000000ca72";
const CREATURE: &str = "00000000-0000-4000-8000-00000000ca73";

#[test]
fn switches_apply_after_modifiers_and_counters_and_expire() {
    let sources = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Switch Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Switch target creature's power and toughness until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Pump Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature gets +2/+0 until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Creature Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"4","oracle_text":""}}"#
        ),
        SWITCH, PUMP, CREATURE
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
        place(SWITCH, A, ZoneKind::Hand, 0),
        place(SWITCH, A, ZoneKind::Hand, 0),
        place(PUMP, A, ZoneKind::Hand, 0),
        place(CREATURE, A, ZoneKind::Battlefield, 1),
        place(CREATURE, A, ZoneKind::Library, 0),
        place(CREATURE, B, ZoneKind::Library, 0),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([120; 16]),
        [120; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let subject = object_in(&engine, None, ZoneKind::Battlefield, CREATURE);
    let stats = |engine: &MagicEngine| {
        let c = engine.current_characteristics(subject).unwrap();
        (c.power.unwrap().get(), c.toughness.unwrap().get())
    };
    assert_eq!(stats(&engine), (2, 5));
    for (spell_id, expected) in [(SWITCH, (5, 2)), (PUMP, (5, 4)), (SWITCH, (4, 5))] {
        let spell = object_in(&engine, Some(A), ZoneKind::Hand, spell_id);
        driver.cast_target(&mut engine, A, spell, Target::Object(subject));
        driver.resolve(&mut engine);
        assert_eq!(stats(&engine), expected);
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
    driver.finish_turn(&mut engine);
    assert_eq!(stats(&engine), (2, 5));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn switch_uses_signed_and_zero_power_after_modifier() {
    for printed in [-2, 0] {
        let sources = format!(
            concat!(
                r#"{{"oracle_id":"{}","name":"Switch Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Switch target creature's power and toughness until end of turn."}}"#,
                "\n",
                r#"{{"oracle_id":"{}","name":"Pump Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature gets +3/+0 until end of turn."}}"#,
                "\n",
                r#"{{"oracle_id":"{}","name":"Creature Witness","layout":"normal","type_line":"Creature — Bear","power":"{}","toughness":"4","oracle_text":""}}"#
            ),
            SWITCH, PUMP, CREATURE, printed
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
            place(SWITCH, A, ZoneKind::Hand),
            place(PUMP, A, ZoneKind::Hand),
            place(CREATURE, A, ZoneKind::Battlefield),
            place(CREATURE, A, ZoneKind::Library),
            place(CREATURE, B, ZoneKind::Library),
        ];
        let mut engine = MagicEngine::new_puzzle(
            MatchId([121; 16]),
            [121; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let subject = object_in(&engine, None, ZoneKind::Battlefield, CREATURE);
        for spell_id in [PUMP, SWITCH] {
            let spell = object_in(&engine, Some(A), ZoneKind::Hand, spell_id);
            driver.cast_target(&mut engine, A, spell, Target::Object(subject));
            driver.resolve(&mut engine);
        }
        let current = engine.current_characteristics(subject).unwrap();
        assert_eq!(
            (
                current.power.unwrap().get(),
                current.toughness.unwrap().get()
            ),
            (4, printed + 3)
        );
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}
