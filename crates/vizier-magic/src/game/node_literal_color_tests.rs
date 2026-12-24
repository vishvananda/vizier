//! A literal replacement uses the color layer and expires at the stated boundary.
use super::test_support::{
    Driver, assert_recipient_roots, move_to_zone, node_fixture_pack, object_in,
};
use crate::state::{ObjectRole, ZoneKind};
use crate::{MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_content_magic::ManaColor;
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BLUE: &str = "00000000-0000-4000-8000-00000000cb31";
const RED: &str = "00000000-0000-4000-8000-00000000cb32";
const TARGET: &str = "00000000-0000-4000-8000-00000000cb33";
const LAND: &str = "00000000-0000-4000-8000-00000000cb34";

#[test]
fn literal_color_replacement_obeys_timestamp_expiration_and_incarnation() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Blue Color Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature becomes blue until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Red Color Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature becomes red until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Two Color Witness","layout":"normal","mana_cost":"{{R}}{{G}}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#
        ),
        BLUE, RED, TARGET, LAND
    );
    let pack = node_fixture_pack(&source);
    let original_colors = ManaColor::Red.runtime_bit() | ManaColor::Green.runtime_bit();
    for departed in [false, true] {
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let cards = vec![
            place(BLUE, A, ZoneKind::Hand),
            place(RED, A, ZoneKind::Hand),
            place(TARGET, B, ZoneKind::Battlefield),
            place(LAND, A, ZoneKind::Library),
            place(LAND, B, ZoneKind::Library),
        ];
        let mut engine = MagicEngine::new_puzzle(
            MatchId([121; 16]),
            [121; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let original = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
        assert_eq!(
            engine
                .current_characteristics(original)
                .unwrap()
                .colors
                .bits(),
            original_colors
        );
        let role = engine.state.active_object(original).unwrap().role.clone();
        let blue = object_in(&engine, Some(A), ZoneKind::Hand, BLUE);
        driver.cast_target(&mut engine, A, blue, Target::Object(original));
        if departed {
            move_to_zone(
                &mut engine,
                original,
                ZoneKind::Graveyard,
                Some(B),
                ObjectRole::ZoneCard,
                driver.next_command,
            );
            driver.next_command += 1;
            let grave = object_in(&engine, Some(B), ZoneKind::Graveyard, TARGET);
            move_to_zone(
                &mut engine,
                grave,
                ZoneKind::Battlefield,
                None,
                role,
                driver.next_command,
            );
            driver.next_command += 1;
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        let current = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
        if departed {
            assert_ne!(current, original);
            assert_eq!(
                engine
                    .current_characteristics(current)
                    .unwrap()
                    .colors
                    .bits(),
                original_colors
            );
        } else {
            assert_eq!(
                engine
                    .current_characteristics(current)
                    .unwrap()
                    .colors
                    .bits(),
                ManaColor::Blue.runtime_bit()
            );
            driver.checkpoint(&engine);
            assert_recipient_roots(&engine);
            let red = object_in(&engine, Some(A), ZoneKind::Hand, RED);
            driver.cast_target(&mut engine, A, red, Target::Object(current));
            driver.resolve(&mut engine);
            assert_eq!(
                engine
                    .current_characteristics(current)
                    .unwrap()
                    .colors
                    .bits(),
                ManaColor::Red.runtime_bit()
            );
            driver.checkpoint(&engine);
            assert_recipient_roots(&engine);
            driver.finish_turn(&mut engine);
            assert_eq!(
                engine
                    .current_characteristics(current)
                    .unwrap()
                    .colors
                    .bits(),
                original_colors
            );
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}
