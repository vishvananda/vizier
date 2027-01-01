//! Each player's graveyard is filtered by that player's own public answer.
use crate::collective_choices::{A, B, BEAR, CRAB, choose, start};
use crate::common::{issued, region, submit};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::PlayerId;
use vizier_magic_wire::state::{DecisionValue, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome};

const SOURCE: &str = include_str!("grave_sifter.jsonl");
const SIFTER: &str = "07a26388-773e-4614-a3de-f133c6694d59";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const WILD: &str = "d50b1d2e-1825-432a-ab73-068fdc356f50";

fn answer(game: &MagicEngine, name: &str) -> DecisionValue {
    DecisionValue::CreatureType(
        game.card_pack()
            .catalog()
            .registries
            .subtypes
            .id_for(name)
            .unwrap(),
    )
}

fn subset(game: &mut MagicEngine, player: PlayerId, pick: Option<&str>) -> MagicOutcome {
    let group = game.pending_object_group_decision().unwrap();
    assert_eq!((group.player, group.authority), (player, player));
    assert_eq!(group.minimum, 0);
    assert_eq!(group.maximum, if player == A { 2 } else { 1 });
    assert!(!group.ordered);
    let objects = pick
        .into_iter()
        .map(|name| object_in(game, Some(player), ZoneKind::Graveyard, name))
        .collect();
    let command = group.choose(objects).expect("offered subset");
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, player, &command)
}

fn check_result(game: &MagicEngine) {
    object_in(game, None, ZoneKind::Battlefield, SIFTER);
    object_in(game, Some(A), ZoneKind::Hand, WILD);
    object_in(game, Some(B), ZoneKind::Hand, CRAB);
    object_in(game, Some(A), ZoneKind::Graveyard, BEAR);
    object_in(game, Some(A), ZoneKind::Graveyard, CRAB);
    object_in(game, Some(B), ZoneKind::Graveyard, BEAR);
    assert!(game.pending_object_group_decision().is_none());
}

#[test]
fn grave_sifter_public_types_and_subsets_resume_from_both_seats() {
    let mut game = start(
        SOURCE,
        SIFTER,
        FOREST,
        6,
        &[
            (BEAR, A, ZoneKind::Graveyard),
            (WILD, A, ZoneKind::Graveyard),
            (CRAB, A, ZoneKind::Graveyard),
            (BEAR, B, ZoneKind::Graveyard),
            (CRAB, B, ZoneKind::Graveyard),
        ],
    );
    for (player, name) in [(A, "Bear"), (B, "Crab")] {
        let value = answer(&game, name);
        for viewer in [A, B] {
            let mut branch = root(&game, viewer).unwrap();
            let outcome = choose(&mut branch, player, value);
            if player == A {
                assert!(
                    matches!(outcome, MagicOutcome::SuspendedValueChoice(ref d) if d.player == B)
                );
            } else {
                assert!(
                    matches!(outcome, MagicOutcome::SuspendedObjectGroup(ref d) if d.player == A)
                );
            }
        }
        let outcome = choose(&mut game, player, value);
        assert!(matches!(
            outcome,
            MagicOutcome::SuspendedValueChoice(_) | MagicOutcome::SuspendedObjectGroup(_)
        ));
    }
    let decision = game.pending_object_group_decision().unwrap();
    let wrong = object_in(&game, Some(A), ZoneKind::Graveyard, CRAB);
    let foreign = object_in(&game, Some(B), ZoneKind::Graveyard, BEAR);
    let wild = object_in(&game, Some(A), ZoneKind::Graveyard, WILD);
    for objects in [vec![wrong], vec![foreign], vec![wild, wild]] {
        let mut forged = game.clone();
        let mut id = forged.pending_command_id().unwrap().0;
        let before = forged.state().canonical_hash();
        let outcome = submit(
            &mut forged,
            &mut id,
            A,
            MagicCommand::ChooseObjectGroup {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                objects,
            },
        );
        assert!(matches!(outcome, MagicOutcome::Rejected(_)));
        assert_eq!(forged.state().canonical_hash(), before);
    }
    for viewer in [A, B] {
        assert!(
            root_with_graph(&game, viewer, |graph| {
                graph
                    .resolution_progress
                    .as_mut()
                    .unwrap()
                    .answers
                    .swap(0, 1);
            })
            .is_err()
        );
        let mut branch = root(&game, viewer).unwrap();
        assert!(matches!(
            subset(&mut branch, A, None),
            MagicOutcome::SuspendedObjectGroup(_)
        ));
        assert!(matches!(
            subset(&mut branch, B, None),
            MagicOutcome::Committed(_)
        ));
        assert!(region(&branch, A, ZoneKind::Hand).is_empty());
        assert!(region(&branch, B, ZoneKind::Hand).is_empty());
    }
    assert!(matches!(
        subset(&mut game, A, Some(WILD)),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    object_in(&game, Some(A), ZoneKind::Graveyard, WILD);
    for viewer in [A, B] {
        assert!(
            root_with_graph(&game, viewer, |graph| {
                graph.pending_object_group.as_mut().unwrap().prior.clear();
            })
            .is_err()
        );
        let mut branch = root(&game, viewer).unwrap();
        assert!(matches!(
            subset(&mut branch, B, Some(CRAB)),
            MagicOutcome::Committed(_)
        ));
        check_result(&branch);
    }
    assert!(matches!(
        subset(&mut game, B, Some(CRAB)),
        MagicOutcome::Committed(_)
    ));
    check_result(&game);
    for viewer in [A, B] {
        check_result(&root(&game, viewer).unwrap());
    }
}
