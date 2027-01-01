//! The second affected creature is selected when the spell resolves.
use crate::bond_choice::{A, B, BOT, MOUNTAIN, SHOCK, cast, fixture, pair, permanent, resolve};
use crate::knight;
use vizier_magic_wire::state::{RelationKind, ZoneKind};
use vizier_magic_wire::{MagicEngine, SimulationError};

const SOURCE: &str = include_str!("joint_assault.jsonl");
const ASSAULT: &str = "0f719e56-5203-4138-bbe9-6a37b8ac2512";
const WING: &str = "55d1f44f-8554-49e7-b36f-92682926e6d0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const FLASH: &str = "e6d13c0d-23ed-41f5-a726-f18d4bb44c9a";

fn size(game: &MagicEngine, creature: &str, expected: i64) {
    let current = game
        .current_characteristics(permanent(game, creature))
        .unwrap();
    assert_eq!(current.power.unwrap().get(), expected);
    assert_eq!(current.toughness.unwrap().get(), expected);
}

#[test]
fn current_pair_is_symmetric_and_only_the_announced_creature_is_targeted() {
    let (mut game, mut id) = fixture(SOURCE, &[WING, FOREST, MOUNTAIN], &[BOT, ASSAULT, SHOCK]);
    pair(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = knight::root(&game, viewer).unwrap();
        let mut serial = 100;
        let target = if viewer == A { WING } else { BOT };
        cast(&mut copy, &mut serial, ASSAULT, Some(target));
        let mut stack = knight::root_with_graph(&copy, viewer, |graph| {
            assert_eq!(graph.relations[0].kind, RelationKind::Paired);
            assert_eq!(graph.stack[0].references.target_groups.len(), 1);
            assert_eq!(graph.stack[0].references.target_groups[0].len(), 1);
        })
        .unwrap();
        resolve(&mut stack, &mut serial);
        for recipient in [A, B] {
            let projected = knight::root(&stack, recipient).unwrap();
            size(&projected, WING, 3);
            size(&projected, BOT, 3);
        }
        assert!(matches!(
            knight::root_with_graph(&copy, viewer, |graph| {
                graph.relations.push(graph.relations[0].clone());
            }),
            Err(SimulationError::InvalidObservation)
        ));
        cast(&mut copy, &mut serial, SHOCK, Some(BOT));
        resolve(&mut copy, &mut serial);
        let mut response = knight::root(&copy, viewer).unwrap();
        resolve(&mut response, &mut serial);
        size(&response, WING, if target == WING { 3 } else { 1 });
        knight::object_in(&response, Some(A), ZoneKind::Graveyard, BOT);
    }
}

#[test]
fn a_pair_created_in_response_is_found_at_resolution() {
    let (mut game, mut id) = fixture(SOURCE, &[WING, FOREST, FOREST, FOREST], &[ASSAULT, FLASH]);
    cast(&mut game, &mut id, ASSAULT, Some(WING));
    for viewer in [A, B] {
        let mut copy = knight::root(&game, viewer).unwrap();
        let mut serial = 100;
        cast(&mut copy, &mut serial, FLASH, None);
        resolve(&mut copy, &mut serial);
        crate::bond_choice::committed(&crate::common::pass(&mut copy, &mut serial));
        let outcome = crate::common::pass(&mut copy, &mut serial);
        assert!(matches!(
            &outcome,
            vizier_magic_wire::MagicOutcome::SuspendedObjectChoice(_)
        ));
        let choice = copy.pending_object_choice_decision().unwrap();
        let command = choice.choose(permanent(&copy, FLASH)).unwrap();
        crate::bond_choice::committed(&crate::bond_choice::answer(
            &mut copy,
            &mut serial,
            &command,
        ));
        resolve(&mut copy, &mut serial);
        size(&copy, WING, 3);
        size(&copy, FLASH, 4);
    }
}
