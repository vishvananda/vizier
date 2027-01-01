use crate::common::{issued, pass};
use crate::knight::{object_in, root, root_with_graph};
use crate::mana_tap::{A, B, FOREST, ISLAND, RING, activate, committed, fixture, permanent};
use vizier_magic_wire::state::{ManaKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, SemanticTriggerCapture};

const SOURCE: &str = include_str!("storm_cauldron.jsonl");
const CAULDRON: &str = "5a51b168-02d1-4eb4-8ccc-614ab6f6cffa";

fn play_island(game: &mut MagicEngine, id: &mut u64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, ISLAND);
    committed(&issued(game, id, A, &MagicCommand::PlayLand { object }));
}

#[test]
fn an_opposing_observer_returns_the_land_through_the_stack() {
    let (game, _) = fixture(
        SOURCE,
        &[
            (CAULDRON, B, ZoneKind::Battlefield),
            (RING, A, ZoneKind::Battlefield),
            (FOREST, A, ZoneKind::Battlefield),
            (ISLAND, A, ZoneKind::Hand),
        ],
    );
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).unwrap();
        let mut id = 100;
        play_island(&mut branch, &mut id);
        activate(&mut branch, &mut id, A, RING);
        let mut branch = root_with_graph(&branch, viewer, |graph| {
            assert!(graph.stack.is_empty());
        })
        .unwrap();
        activate(&mut branch, &mut id, A, ISLAND);
        let mut after = root_with_graph(&branch, viewer, |graph| {
            let [entry] = graph.stack.as_slice() else {
                panic!("one bounce trigger");
            };
            let ability = entry.references.triggered.as_ref().unwrap();
            assert_eq!(ability.controller, B);
            assert!(entry.references.target_groups.is_empty());
            assert!(matches!(
                ability.captures.as_slice(),
                [
                    SemanticTriggerCapture::Player(A),
                    SemanticTriggerCapture::Object(_)
                ]
            ));
            let player = graph.players.iter().find(|row| row.id == A).unwrap();
            assert!(player.mana.iter().any(|unit| unit.kind == ManaKind::Blue));
        })
        .unwrap();
        assert!(
            root_with_graph(&branch, viewer, |graph| {
                let entry = graph.stack[0].references.triggered.as_mut().unwrap();
                entry.captures.truncate(1);
            })
            .is_err()
        );
        permanent(&after, A, ISLAND);
        committed(&pass(&mut after, &mut id));
        committed(&pass(&mut after, &mut id));
        let mut returned = root(&after, viewer).unwrap();
        permanent(&returned, A, FOREST);
        permanent(&returned, A, RING);
        play_island(&mut returned, &mut id);
        root_with_graph(&returned, viewer, |graph| {
            let player = graph.players.iter().find(|row| row.id == A).unwrap();
            assert_eq!(player.turn_usage.lands_played.get(), 2);
            assert!(graph.stack.is_empty());
        })
        .unwrap();
    }
}
