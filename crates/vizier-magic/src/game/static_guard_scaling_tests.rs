//! One static guard program answers once for each source in a query, and the
//! checked mode compares that answer with a new evaluation (rule 611.3a).

use super::test_support::node_fixture_pack;
use crate::state::ZoneKind;
use crate::state::profile::{begin_transition_counts, finish_transition_counts};
use crate::state::{CharacteristicQuery, derive_characteristics};
use crate::{MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const SOURCES: usize = 3;

fn game(creatures: usize, multicolored: bool) -> (MagicEngine, Vec<ObjectId>) {
    let card = |id: &str, name: &str, cost: &str, text: &str| {
        serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-0000000{id}"), "name": name,
            "layout": "normal", "mana_cost": cost, "type_line": "Creature — Bird",
            "oracle_text": text, "power": "2", "toughness": "2",
        })
        .to_string()
    };
    // The guard reads the board through one general program.
    let pack = node_fixture_pack(
        &[
            card(
                "0c101",
                "Guard Source",
                "{0}",
                "As long as you control another multicolored permanent, creatures you control get +1/+1.",
            ),
            card(
                "0c102",
                "Guard Filler",
                if multicolored { "{W}{U}" } else { "{W}" },
                "",
            ),
        ]
        .join("\n"),
    );
    let id = |name| pack.id_for_name(name).expect("definition");
    let place = |definition, zone| PuzzleCard {
        definition,
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![place(id("Guard Source"), ZoneKind::Battlefield); SOURCES];
    cards.extend(vec![
        place(id("Guard Filler"), ZoneKind::Battlefield);
        creatures - SOURCES
    ]);
    let engine = MagicEngine::new_puzzle(
        MatchId([7; 16]),
        [7; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let objects = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    assert_eq!(objects.len(), creatures);
    (engine, objects)
}

#[test]
fn a_guard_program_answers_once_for_each_source() {
    for creatures in [50, 100, 200] {
        for holds in [false, true] {
            let (engine, objects) = game(creatures, holds);
            let (state, rules) = (&engine.state, &engine.characteristic_rules);
            let catalog = engine.pack.catalog();
            let expected = if holds { 2 + SOURCES } else { 2 };

            crate::state::forget_derived(state);
            begin_transition_counts();
            let mut query = CharacteristicQuery::cached(state, catalog, rules, false);
            for object in &objects {
                let power = query.derive(*object).unwrap().power.unwrap().get();
                assert_eq!(power, i64::try_from(expected).unwrap());
            }
            let counts = finish_transition_counts();
            assert_eq!(counts.permanent_condition_cache_misses, SOURCES);
            assert_eq!(counts.permanent_condition_reference_checks, 0);

            crate::state::forget_derived(state);
            begin_transition_counts();
            let mut query = CharacteristicQuery::cached(state, catalog, rules, true);
            for object in &objects {
                assert_eq!(
                    query.derive(*object),
                    derive_characteristics(state, catalog, rules, *object)
                );
            }
            let counts = finish_transition_counts();
            assert!(counts.permanent_condition_reference_checks > 0);
        }
    }
}
