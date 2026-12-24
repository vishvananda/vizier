//! Entry triggers retain the event's exact battlefield incarnation.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const FORCEMAGE: &str = "0daed54c-ced9-4910-b62f-693f25190607";
const UNICORN: &str = "1e0cdff3-3ec5-41fc-8053-f072bae156b3";
const BEAR: &str = "00000000-0000-4000-8000-00000000ca11";
const BOUNCE: &str = "00000000-0000-4000-8000-00000000ca12";
const LAND: &str = "00000000-0000-4000-8000-00000000ca13";
const SHROUD: &str = "00000000-0000-4000-8000-00000000ca14";

#[test]
fn node_entry_subject_survives_its_source_but_not_its_own_departure() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Primal Forcemage","layout":"normal","mana_cost":"{{2}}{{G}}","type_line":"Creature — Elf Shaman","power":"2","toughness":"2","oracle_text":"Whenever another creature you control enters, that creature gets +3/+3 until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Good-Fortune Unicorn","layout":"normal","mana_cost":"{{1}}{{G}}{{W}}","type_line":"Creature — Unicorn","power":"2","toughness":"2","oracle_text":"Whenever another creature you control enters, put a +1/+1 counter on that creature."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Entering Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bear","power":"1","toughness":"1","oracle_text":"Flash","keywords":["Flash"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Bounce Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Return target creature to its owner's hand."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Shrouded Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bear","power":"1","toughness":"1","oracle_text":"Shroud","keywords":["Shroud"]}}"#
        ),
        FORCEMAGE, UNICORN, BEAR, BOUNCE, LAND, SHROUD
    );
    // 0 leaves both, 1 removes the source, 2 removes the entrant,
    // 3 returns the entrant as a new incarnation; 4 enters with shroud.
    for observer in [FORCEMAGE, UNICORN] {
        for departure in 0..=4 {
            let entrant_id = if departure == 4 { SHROUD } else { BEAR };
            let pack = node_fixture_pack(&source);
            let place = |id, owner, zone| PuzzleCard {
                definition: pack.id_for_oracle(id).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            };
            let cards = vec![
                place(observer, A, ZoneKind::Battlefield),
                place(entrant_id, A, ZoneKind::Hand),
                place(BOUNCE, A, ZoneKind::Hand),
                place(LAND, A, ZoneKind::Library),
                place(LAND, B, ZoneKind::Library),
            ];
            let mut engine = MagicEngine::new_puzzle(
                MatchId([99; 16]),
                [99; 32],
                pack,
                &PuzzleSetup {
                    life: [20, 20],
                    cards,
                },
            )
            .unwrap();
            let mut driver = Driver::new();
            driver.enter_main(&mut engine);
            let entrant = object_in(&engine, Some(A), ZoneKind::Hand, entrant_id);
            driver.commit(&mut engine, A, MagicCommand::CastSpell { object: entrant });
            // Resolving the spell creates a trigger, keeping the stack count
            // unchanged; one priority window leaves that trigger pending.
            driver.pass_window(&mut engine);
            let entrant = object_in(&engine, None, ZoneKind::Battlefield, entrant_id);
            let source = object_in(&engine, None, ZoneKind::Battlefield, observer);
            driver.checkpoint(&engine);
            assert_recipient_roots(&engine);
            if (1..=3).contains(&departure) {
                let bounce = object_in(&engine, Some(A), ZoneKind::Hand, BOUNCE);
                driver.cast_target(
                    &mut engine,
                    A,
                    bounce,
                    Target::Object(if departure == 1 { source } else { entrant }),
                );
                driver.resolve(&mut engine);
            }
            let active_entrant = if departure == 3 {
                let in_hand = object_in(&engine, Some(A), ZoneKind::Hand, BEAR);
                driver.commit(&mut engine, A, MagicCommand::CastSpell { object: in_hand });
                driver.pass_window(&mut engine);
                let returned = object_in(&engine, None, ZoneKind::Battlefield, BEAR);
                assert_ne!(returned, entrant);
                driver.resolve(&mut engine);
                returned
            } else {
                entrant
            };
            driver.resolve(&mut engine);
            if departure == 2 {
                object_in(&engine, Some(A), ZoneKind::Hand, BEAR);
            } else {
                let current = engine.current_characteristics(active_entrant).unwrap();
                assert_eq!(
                    current.power.unwrap().get(),
                    if observer == FORCEMAGE { 4 } else { 2 }
                );
                if observer == UNICORN {
                    assert_eq!(
                        engine
                            .state
                            .active_object(active_entrant)
                            .unwrap()
                            .counters
                            .get(&super::PLUS_ONE_PLUS_ONE_COUNTER)
                            .unwrap()
                            .get(),
                        1
                    );
                }
            }
            driver.checkpoint(&engine);
            assert_recipient_roots(&engine);
        }
    }
}
