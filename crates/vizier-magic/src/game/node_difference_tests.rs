//! An excluded source denotes its exact incarnation, including after departure.
use super::test_support::{
    Driver, assert_recipient_roots, move_to_zone, node_fixture_pack, object_in,
};
use crate::state::{ObjectRole, ZoneKind};
use crate::{AbilityActivation, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SOURCE: &str = "00000000-0000-4000-8000-00000000cb11";
const OTHER: &str = "00000000-0000-4000-8000-00000000cb12";
const LAND: &str = "00000000-0000-4000-8000-00000000cb13";

#[test]
fn other_creatures_exclude_only_the_original_source_incarnation() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Difference Witness","layout":"normal","mana_cost":"{{1}}{{G}}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":"{{0}}: Put a +1/+1 counter on each other creature you control."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Other Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#
        ),
        SOURCE, OTHER, LAND
    );
    let pack = node_fixture_pack(&source);
    for departure in 0..=2 {
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut engine = MagicEngine::new_puzzle(
            MatchId([118; 16]),
            [118; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![
                    place(SOURCE, A, ZoneKind::Battlefield),
                    place(OTHER, A, ZoneKind::Battlefield),
                    place(LAND, A, ZoneKind::Library),
                    place(LAND, B, ZoneKind::Library),
                ],
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let original = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
        let role = engine.state.active_object(original).unwrap().role.clone();
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: original,
                    ability_ordinal: 0,
                },
            },
        );
        if departure > 0 {
            move_to_zone(
                &mut engine,
                original,
                ZoneKind::Graveyard,
                Some(A),
                ObjectRole::ZoneCard,
                driver.next_command,
            );
            driver.next_command += 1;
            if departure == 2 {
                let grave = object_in(&engine, Some(A), ZoneKind::Graveyard, SOURCE);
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
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        let count = |id| {
            engine
                .state
                .active_object(id)
                .unwrap()
                .counters
                .get(&super::PLUS_ONE_PLUS_ONE_COUNTER)
                .map_or(0, |n| n.get())
        };
        let other = object_in(&engine, None, ZoneKind::Battlefield, OTHER);
        assert_eq!(count(other), 1);
        if departure != 1 {
            let current = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
            assert_eq!(count(current), i64::from(departure != 0));
            assert_eq!(current == original, departure == 0);
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}
