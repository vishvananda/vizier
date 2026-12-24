//! Ordered graveyard selection stays ordered through recipient reconstruction.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{AbilityActivation, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DIGGER: &str = "b526962e-be8a-4803-b038-57869bb96751";
const FOREST: &str = "00000000-0000-4000-8000-00000000ca81";
const BOTTOM: &str = "00000000-0000-4000-8000-00000000ca82";
const TOP: &str = "00000000-0000-4000-8000-00000000ca83";
const OPPONENT: &str = "00000000-0000-4000-8000-00000000ca84";

#[test]
fn digger_moves_only_the_actual_top_card_to_library_bottom() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Soldevi Digger","layout":"normal","mana_cost":"{{2}}","type_line":"Artifact","oracle_text":"{{2}}: Put the top card of your graveyard on the bottom of your library."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Lower Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bear","power":"1","toughness":"1","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Upper Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Opponent Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bear","power":"3","toughness":"3","oracle_text":""}}"#
        ),
        DIGGER, FOREST, BOTTOM, TOP, OPPONENT
    );
    for occupied in [false, true] {
        let pack = node_fixture_pack(&source);
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut cards = vec![
            place(DIGGER, A, ZoneKind::Battlefield),
            place(FOREST, A, ZoneKind::Battlefield),
            place(FOREST, A, ZoneKind::Battlefield),
            place(FOREST, A, ZoneKind::Library),
            place(FOREST, B, ZoneKind::Library),
            place(OPPONENT, B, ZoneKind::Graveyard),
        ];
        if occupied {
            cards.extend([
                place(BOTTOM, A, ZoneKind::Graveyard),
                place(TOP, A, ZoneKind::Graveyard),
            ]);
        }
        let mut engine = MagicEngine::new_puzzle(
            MatchId([108; 16]),
            [108; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        if occupied {
            let grave = engine.location(ZoneKind::Graveyard, Some(A));
            assert_eq!(
                engine.objects_in(grave).last().copied(),
                Some(object_in(&engine, Some(A), ZoneKind::Graveyard, TOP))
            );
        }
        for _ in 0..2 {
            let activation = engine.available_mana_abilities(A)[0];
            driver.commit(
                &mut engine,
                A,
                MagicCommand::ActivateManaAbility { activation },
            );
        }
        let digger = object_in(&engine, None, ZoneKind::Battlefield, DIGGER);
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: digger,
                    ability_ordinal: 0,
                },
            },
        );
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        object_in(&engine, Some(B), ZoneKind::Graveyard, OPPONENT);
        let library = engine.location(ZoneKind::Library, Some(A));
        if occupied {
            object_in(&engine, Some(A), ZoneKind::Graveyard, BOTTOM);
            let moved = object_in(&engine, Some(A), ZoneKind::Library, TOP);
            assert_eq!(engine.objects_in(library).first().copied(), Some(moved));
        } else {
            assert_eq!(engine.objects_in(library).len(), 1);
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}
