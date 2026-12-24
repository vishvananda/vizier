//! Intervening conditions compare other permanents to the source incarnation.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{AbilityActivation, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

#[test]
fn another_creature_condition_rechecks_after_the_source_or_other_leaves() {
    const SOURCE: &str = "00000000-0000-4000-8000-00000000f911";
    const OTHER: &str = "00000000-0000-4000-8000-00000000f912";
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Other Elf Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elf","power":"1","toughness":"1","oracle_text":"When this creature enters, if you control another Elf, you gain 2 life.\n{0}, Sacrifice this creature: You gain 1 life."});
    let other = serde_json::json!({"oracle_id":OTHER,"name":"Other Elf","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elf","power":"1","toughness":"1","oracle_text":"{0}, Sacrifice this creature: You gain 1 life."});
    for remove_source in [true, false] {
        let pack = node_fixture_pack(&format!("{source}\n{other}"));
        let cards = [(SOURCE, ZoneKind::Hand), (OTHER, ZoneKind::Battlefield)]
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
            MatchId([139; 16]),
            [139; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let source_card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SOURCE);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell {
                object: source_card,
            },
        );
        // One priority round resolves the spell and leaves its entry trigger
        // pending, even though the stack size stays the same.
        driver.pass_window(&mut engine);
        assert_recipient_roots(&engine);
        let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
        let other = object_in(&engine, None, ZoneKind::Battlefield, OTHER);
        let (sacrifice, ordinal) = if remove_source {
            (source, 1)
        } else {
            (other, 0)
        };
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: sacrifice,
                    ability_ordinal: ordinal,
                },
            },
        );
        driver.resolve(&mut engine);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 21);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        assert_eq!(
            engine.player(PlayerId(1)).unwrap().life.get(),
            if remove_source { 23 } else { 21 }
        );
        assert_recipient_roots(&engine);
    }
}
