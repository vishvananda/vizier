//! Which door of a target Room is locked or unlocked is chosen as the ability
//! resolves, and each recipient's root keeps the Room across that wait (rules
//! 608.2d and 709.5).
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
};

const SOURCE: &str = include_str!("door_choice.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const KEYS: &str = "62320290-ac8e-4f92-bb06-3368f66ae0a9";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ROOM: &str = "4122720b-cad9-4ebb-b458-be71411c21e3";

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let cards = [KEYS, ROOM, FOREST, FOREST, FOREST]
        .into_iter()
        .map(|oracle| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: A,
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([85; 16]),
        [85; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

#[test]
fn the_door_to_lock_or_unlock_is_asked_in_each_recipient_root() {
    let game = fixture();
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).unwrap();
        let keys = object_in(&branch, None, ZoneKind::Battlefield, KEYS);
        let room = object_in(&branch, None, ZoneKind::Battlefield, ROOM);
        let mut id = 1000;
        let targeted = submit(
            &mut branch,
            &mut id,
            A,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: keys,
                    ability_ordinal: 1,
                },
            },
        );
        let MagicOutcome::Suspended(targets) = targeted else {
            panic!("room target: {targeted:?}");
        };
        let command = targets
            .choose_single(Target::Object(room))
            .expect("legal Room");
        id = branch.pending_command_id().unwrap().0;
        let outcome = submit(&mut branch, &mut id, A, command);
        finish_payment(&mut branch, &mut id, outcome);
        let first = pass(&mut branch, &mut id);
        assert!(matches!(first, MagicOutcome::Committed(_)), "{first:?}");
        let second = pass(&mut branch, &mut id);
        assert!(
            branch.pending_value_decision().is_some(),
            "door choice: {second:?}"
        );
        for recipient in [A, B] {
            view_roundtrip_and_root(&branch, recipient, "door-choice", "door");
        }
        let chooser = root(&branch, A).unwrap();
        let choice = chooser.pending_value_decision().expect("door choice");
        assert_eq!(choice.candidates.len(), 2);
    }
}
