//! Consecutive public choices and the controller's own sacrifice receipt.
use crate::common::{issued, issued_payment, pass, region, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BREW: &str = "b831d3f8-07ce-4172-ba29-213cac414c9a";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";

fn cast(choices: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("deadly_brew.jsonl"));
    let mut rows = vec![
        (BREW, A, ZoneKind::Hand),
        (SWAMP, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Graveyard),
        (SHOCK, A, ZoneKind::Graveyard),
        (CRAB, B, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Library),
        (SWAMP, B, ZoneKind::Library),
    ];
    if choices {
        rows.extend([
            (BEAR, A, ZoneKind::Battlefield),
            (MEMNITE, A, ZoneKind::Battlefield),
            (THOPTER, B, ZoneKind::Battlefield),
        ]);
    }
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([81; 16]),
        [81; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..12 {
        let context = game.state().active_flow_context().unwrap();
        if context.flow().turn.phase == PhaseKind::PrecombatMain {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    let object = object_in(&game, Some(A), ZoneKind::Hand, BREW);
    match issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object }) {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            let pending = game.pending_command_id().unwrap();
            assert!(matches!(
                issued_payment(&mut game, &payment, ClientCommandId(pending.0)),
                MagicOutcome::Committed(_)
            ));
            id = pending.0 + 1;
        }
        other => panic!("unexpected cast outcome {other:?}"),
    }
    (game, id)
}

fn permanent(game: &MagicEngine, name: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, name)
}

fn choosing(game: &MagicEngine, actor: PlayerId) -> MagicEngine {
    let viewer = if actor == A { B } else { A };
    let mut private = false;
    let other = root_with_graph(game, viewer, |graph| {
        private = graph.is_private_wait_for(viewer);
    });
    if private {
        assert!(matches!(other, Err(SimulationError::IncompleteKnowledge)));
    } else {
        let observer = other.unwrap();
        assert!(
            observer
                .pending_object_group_decision()
                .is_none_or(|d| d.authority == actor)
        );
    }
    let copy = root(game, actor).unwrap();
    let decision = copy.pending_object_group_decision().unwrap();
    assert_eq!(decision.authority, actor);
    assert_eq!(decision.player, actor);
    assert!(!decision.ordered);
    copy
}

fn sacrifice(game: &MagicEngine, actor: PlayerId, options: [&str; 2]) -> MagicEngine {
    let mut copy = choosing(game, actor);
    let pending = copy.pending_object_group_decision().unwrap();
    assert_eq!((pending.minimum, pending.maximum), (1, 1));
    let offered = options.map(|name| permanent(&copy, name));
    assert_eq!(pending.candidates.len(), 2);
    for id in offered {
        assert!(pending.candidates.contains(&id));
    }
    assert!(pending.choose(vec![]).is_none());
    assert!(pending.choose(offered.to_vec()).is_none());
    assert!(pending.choose(vec![permanent(&copy, FOREST)]).is_none());
    let command = pending.choose(vec![offered[0]]).unwrap();
    let mut id = copy.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut copy, &mut id, actor, &command),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    copy
}

fn check_result(game: &MagicEngine, returned: bool) {
    assert!(game.open_decision().is_none());
    object_in(game, Some(A), ZoneKind::Graveyard, BREW);
    object_in(game, Some(A), ZoneKind::Graveyard, BEAR);
    object_in(game, Some(B), ZoneKind::Graveyard, CRAB);
    object_in(game, Some(A), ZoneKind::Graveyard, SHOCK);
    permanent(game, MEMNITE);
    permanent(game, THOPTER);
    let zone = if returned {
        ZoneKind::Hand
    } else {
        ZoneKind::Graveyard
    };
    object_in(game, Some(A), zone, ISLAND);
    assert_eq!(region(game, A, ZoneKind::Hand).len(), usize::from(returned));
}

#[test]
fn both_players_choose_before_the_controller_may_return_a_different_card() {
    let (game, id) = cast(true);
    for viewer in [A, B] {
        let mut stack = root(&game, viewer).unwrap();
        let mut next = id;
        crate::knight::resolve(&mut stack, &mut next);
        assert_eq!(stack.pending_object_group_decision().unwrap().authority, A);
        let first = sacrifice(&stack, A, [BEAR, MEMNITE]);
        // CR 101.4. Both answers precede the single sacrifice batch.
        permanent(&first, BEAR);
        permanent(&first, CRAB);
        let second = sacrifice(&first, B, [CRAB, THOPTER]);
        for take in [true, false] {
            let mut result = choosing(&second, A);
            let choice = result.pending_object_group_decision().unwrap();
            let old = object_in(&result, Some(A), ZoneKind::Graveyard, ISLAND);
            assert_eq!((choice.minimum, choice.maximum), (0, 1));
            assert_eq!(choice.candidates, vec![old]);
            let picks = if take { vec![old] } else { vec![] };
            let command = choice.choose(picks).unwrap();
            let mut id = result.pending_command_id().unwrap().0;
            assert!(matches!(
                issued(&mut result, &mut id, A, &command),
                MagicOutcome::Committed(_)
            ));
            check_result(&result, take);
            for seat in [A, B] {
                check_result(&root(&result, seat).unwrap(), take);
            }
        }
    }
}

#[test]
fn an_opponents_sacrifice_cannot_enable_the_return() {
    let (game, id) = cast(false);
    for viewer in [A, B] {
        let mut stack = root(&game, viewer).unwrap();
        let mut next = id;
        crate::knight::resolve(&mut stack, &mut next);
        assert!(stack.open_decision().is_none());
        object_in(&stack, Some(B), ZoneKind::Graveyard, CRAB);
        object_in(&stack, Some(A), ZoneKind::Graveyard, ISLAND);
        object_in(&stack, Some(A), ZoneKind::Graveyard, BREW);
        assert!(region(&stack, A, ZoneKind::Hand).is_empty());
    }
}
