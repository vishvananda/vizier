//! A disjunctive static selector contributes once to each matching object.
use super::test_support::{
    Driver, assert_recipient_roots, move_to_zone, node_fixture_pack, object_in,
};
use crate::state::{ObjectRole, ZoneKind};
use crate::{MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SOURCE: &str = "00000000-0000-4000-8000-00000000c341";
const GOBLIN: &str = "00000000-0000-4000-8000-00000000c342";
const ORC: &str = "00000000-0000-4000-8000-00000000c343";
const BOTH: &str = "00000000-0000-4000-8000-00000000c344";
const ELF: &str = "00000000-0000-4000-8000-00000000c345";

#[test]
fn subtype_union_applies_once_and_tracks_source_and_controller() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Union Lord","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Goblin","power":"2","toughness":"2","oracle_text":"Other Goblins and Orcs you control get +1/+1."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Union Goblin","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Goblin","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Union Orc","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Orc","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Union Both","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Goblin Orc","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Union Elf","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""}}"#
        ),
        SOURCE, GOBLIN, ORC, BOTH, ELF
    );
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
        place(SOURCE, A, ZoneKind::Battlefield),
        place(GOBLIN, A, ZoneKind::Battlefield),
        place(ORC, A, ZoneKind::Battlefield),
        place(BOTH, A, ZoneKind::Battlefield),
        place(ELF, A, ZoneKind::Battlefield),
        place(GOBLIN, B, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        cards.extend((0..3).map(|_| place(ELF, player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([135; 16]),
        [135; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let check = |engine: &MagicEngine, active: bool| {
        for (id, owner, expected) in [
            (SOURCE, A, 2),
            (GOBLIN, A, if active { 3 } else { 2 }),
            (GOBLIN, B, 2),
            (ORC, A, if active { 3 } else { 2 }),
            (BOTH, A, if active { 3 } else { 2 }),
            (ELF, A, 2),
        ] {
            if id == SOURCE && !active {
                continue;
            }
            let definition = engine.card_pack().id_for_oracle(id).unwrap();
            let object = engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .find(|object| {
                    engine.card_definition(*object) == Some(definition)
                        && engine.controller(*object) == Some(owner)
                })
                .unwrap();
            let current = engine.current_characteristics(object).unwrap();
            assert_eq!(current.power.unwrap().get(), expected, "{id}");
            assert_eq!(current.toughness.unwrap().get(), expected, "{id}");
        }
    };
    check(&engine, true);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(A),
        ObjectRole::ZoneCard,
        100,
    );
    check(&engine, false);
    assert_recipient_roots(&engine);
}
