//! Each player's current library top is selected without disclosing the tail.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "00000000-0000-4000-8000-00000000cb21";
const TOP_A: &str = "00000000-0000-4000-8000-00000000cb22";
const TAIL_A: &str = "00000000-0000-4000-8000-00000000cb23";
const TOP_B: &str = "00000000-0000-4000-8000-00000000cb24";
const TAIL_B: &str = "00000000-0000-4000-8000-00000000cb25";

#[test]
fn exile_visits_each_nonempty_library_without_touching_its_tail() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Library Tops Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Sorcery","oracle_text":"Exile the top card of each player's library."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Top A","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Tail A","layout":"normal","type_line":"Basic Land — Plains","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Top B","layout":"normal","type_line":"Basic Land — Island","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Tail B","layout":"normal","type_line":"Basic Land — Mountain","oracle_text":""}}"#
        ),
        SPELL, TOP_A, TAIL_A, TOP_B, TAIL_B
    );
    let pack = node_fixture_pack(&source);
    for empty_opponent in [false, true] {
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut cards = vec![
            place(SPELL, A, ZoneKind::Hand),
            place(TAIL_A, A, ZoneKind::Library),
            place(TOP_A, A, ZoneKind::Library),
        ];
        if !empty_opponent {
            cards.extend([
                place(TAIL_B, B, ZoneKind::Library),
                place(TOP_B, B, ZoneKind::Library),
            ]);
        }
        let mut engine = MagicEngine::new_puzzle(
            MatchId([120; 16]),
            [120; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let a_top = object_in(&engine, Some(A), ZoneKind::Library, TOP_A);
        let a_tail = object_in(&engine, Some(A), ZoneKind::Library, TAIL_A);
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Library, Some(A)))
                .last(),
            Some(&a_top)
        );
        let b_top =
            (!empty_opponent).then(|| object_in(&engine, Some(B), ZoneKind::Library, TOP_B));
        if let Some(b_top) = b_top {
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Library, Some(B)))
                    .last(),
                Some(&b_top)
            );
        }
        let spell = object_in(&engine, Some(A), ZoneKind::Hand, SPELL);
        driver.commit(&mut engine, A, MagicCommand::CastSpell { object: spell });
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        assert_ne!(object_in(&engine, None, ZoneKind::Exile, TOP_A), a_top);
        assert_eq!(
            engine.objects_in(engine.location(ZoneKind::Library, Some(A))),
            &[a_tail]
        );
        if let Some(b_top) = b_top {
            assert_ne!(object_in(&engine, None, ZoneKind::Exile, TOP_B), b_top);
            assert!(
                engine
                    .batches()
                    .iter()
                    .flat_map(|batch| &batch.events)
                    .any(|event| {
                        if let crate::state::MagicEventKind::ZoneChanged(batch) = &event.kind {
                            batch
                                .transitions
                                .iter()
                                .any(|entry| entry.old_object == a_top)
                                && batch
                                    .transitions
                                    .iter()
                                    .any(|entry| entry.old_object == b_top)
                        } else {
                            false
                        }
                    }),
                "both libraries move in one simultaneous event"
            );
            object_in(&engine, Some(B), ZoneKind::Library, TAIL_B);
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Library, Some(B)))
                    .len(),
                1
            );
        } else {
            assert!(
                engine
                    .objects_in(engine.location(ZoneKind::Library, Some(B)))
                    .is_empty()
            );
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}
