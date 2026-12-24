//! A death trigger follows the specific card that entered the graveyard.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{AbilityActivation, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, PlayerId};

#[test]
fn self_death_returns_only_the_same_graveyard_incarnation() {
    const CREATURE: &str = "00000000-0000-4000-8000-00000000f901";
    const EXILE: &str = "00000000-0000-4000-8000-00000000f902";
    let creature = serde_json::json!({"oracle_id":CREATURE,"name":"Successor Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Insect","power":"1","toughness":"1","oracle_text":"When this creature dies, return it to its owner's hand.\n{0}, Sacrifice this creature: You gain 1 life."});
    let exile = serde_json::json!({"oracle_id":EXILE,"name":"Exile Probe","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Exile target card from a graveyard."});
    for moved in [false, true] {
        let pack = node_fixture_pack(&format!("{creature}\n{exile}"));
        let cards = [(CREATURE, ZoneKind::Battlefield), (EXILE, ZoneKind::Hand)]
            .into_iter()
            .map(|(oracle, zone)| PuzzleCard {
                definition: pack.id_for_oracle(oracle).unwrap(),
                owner: PlayerId(1),
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([138; 16]),
            [138; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let source = object_in(&engine, None, ZoneKind::Battlefield, CREATURE);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 1,
                },
            },
        );
        let grave_card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, CREATURE);
        assert_recipient_roots(&engine);
        if moved {
            let instant = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, EXILE);
            driver.cast_target(
                &mut engine,
                PlayerId(1),
                instant,
                Target::Object(grave_card),
            );
            driver.resolve(&mut engine);
            assert_recipient_roots(&engine);
        }
        driver.resolve(&mut engine);
        let zone = if moved {
            ZoneKind::Exile
        } else {
            ZoneKind::Hand
        };
        let owner = if moved { None } else { Some(PlayerId(1)) };
        object_in(&engine, owner, zone, CREATURE);
        assert_recipient_roots(&engine);
    }
}
