//! Distinct counter kinds form one mandatory choice apiece on a creation receipt.
use crate::common::{issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{CounterKindId, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const PETS: &str = "497cb281-e057-42fc-937d-512855b74159";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ELVES: &str = "68954295-54e3-4303-a6bc-fc4547a4e3a3";
const FANGS: &str = "dfa8415d-2474-46ca-b92f-6e12e3268cf5";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn setup(donors: bool) -> (MagicEngine, u64) {
    use ZoneKind::{Battlefield, Hand, Library};
    let pack = wire_pack(include_str!("exotic_pets.jsonl"));
    let mut rows = vec![
        (PETS, A, Hand, 0),
        (ELVES, B, Battlefield, 3),
        (ISLAND, A, Battlefield, 0),
        (ISLAND, A, Battlefield, 0),
        (PLAINS, A, Battlefield, 0),
    ];
    if donors {
        rows.extend([
            (BEAR, A, Battlefield, 2),
            (ELVES, A, Battlefield, 1),
            (FANGS, A, Hand, 0),
            (SWAMP, A, Battlefield, 0),
            (SWAMP, A, Battlefield, 0),
        ]);
    }
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, Library, 0), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([72; 16]),
        [72; 32],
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
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    if donors {
        tap_mana(&mut game, &mut id, A, SWAMP, 2);
        let bear = object_in(&game, None, Battlefield, BEAR);
        crate::knight::cast_target(&mut game, &mut id, A, FANGS, bear);
        resolve(&mut game, &mut id);
    }
    tap_mana(&mut game, &mut id, A, ISLAND, 2);
    tap_mana(&mut game, &mut id, A, PLAINS, 1);
    let object = object_in(&game, Some(A), Hand, PETS);
    let cast = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = cast {
        let command = game.pending_command_id().unwrap();
        let outcome = issued_payment(&mut game, &payment, command);
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
        id = command.0 + 1;
    } else {
        assert!(matches!(cast, MagicOutcome::Committed(_)));
    }
    (game, id)
}

fn tokens(game: &MagicEngine) -> Vec<ObjectId> {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .filter(|id| flow.object(*id).unwrap().is_token())
        .collect()
}

fn counters(game: &MagicEngine, object: ObjectId, kind: u32) -> i64 {
    let flow = game.state().active_flow_context().unwrap();
    flow.object(object)
        .unwrap()
        .counters
        .get(&CounterKindId(kind))
        .map_or(0, |value| value.get())
}

fn wait(game: &mut MagicEngine, id: &mut u64) {
    resolve(game, id);
    let pending = game.pending_target_decision().unwrap();
    assert_eq!((pending.authority, pending.player), (A, A));
    let fish = tokens(game);
    assert_eq!(fish.len(), 2);
    assert_eq!(pending.groups.len(), 2);
    for (group, kind) in pending.groups.iter().zip([1, 43]) {
        assert_eq!((group.id, group.minimum, group.maximum), (kind, 1, 1));
        assert_eq!(group.legal_targets.len(), 2);
        for &token in &fish {
            assert!(group.legal_targets.contains(&Target::Object(token)));
            assert_eq!(counters(game, token, kind), 0);
        }
    }
}

fn finish(game: &mut MagicEngine, split: bool) {
    let pending = game.pending_target_decision().unwrap();
    let fish = tokens(game);
    let first = fish[0];
    let second = fish[usize::from(split)];
    let choice = |group_id, token| TargetSelection {
        group_id,
        targets: vec![Target::Object(token)],
        divisions: Vec::new(),
    };
    let command = |groups| MagicCommand::ChooseTargets {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        groups,
    };
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let mut id = game.pending_command_id().unwrap().0;
    for invalid in [
        vec![choice(1, first)],
        vec![choice(1, first), choice(1, second)],
        vec![choice(1, bear), choice(43, second)],
    ] {
        let before = game.state().clone();
        let rejected = submit(game, &mut id, A, command(invalid));
        assert!(matches!(
            rejected,
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        ));
        assert_eq!(game.state(), &before);
        assert_eq!(game.pending_target_decision().unwrap(), pending);
    }
    let answer = command(vec![choice(1, first), choice(43, second)]);
    assert!(matches!(
        issued(game, &mut id, A, &answer),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(tokens(game), fish);
    assert_eq!(counters(game, first, 1), 1);
    assert_eq!(counters(game, fish[1], 1), 0);
    assert_eq!(counters(game, second, 43), 1);
    assert_eq!(counters(game, fish[usize::from(!split)], 43), 0);
    assert_eq!(counters(game, bear, 1), 3);
    assert_eq!(counters(game, bear, 43), 1);
    object_in(game, Some(A), ZoneKind::Graveyard, PETS);
}

#[test]
fn distinct_kinds_split_or_stack_in_recipient_roots() {
    let (mut game, mut id) = setup(true);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 1000;
        wait(&mut copy, &mut next);
        finish(&mut copy, viewer == B);
    }
    wait(&mut game, &mut id);
    view_roundtrip_and_root(&game, B, "exotic-pets", "counter recipients");
    let altered = root_with_graph(&game, A, |graph| {
        graph.pending_targets.as_mut().unwrap().groups.pop();
    });
    assert!(altered.is_err());
    let mut resumed = root(&game, A).unwrap();
    finish(&mut resumed, false);
    finish(&mut game, true);
    for viewer in [A, B] {
        let after = root(&game, viewer).unwrap();
        assert_eq!(tokens(&after).len(), 2);
    }
}

#[test]
fn opposing_counters_create_no_choice_in_either_root() {
    let (game, _) = setup(false);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 1000;
        resolve(&mut copy, &mut next);
        assert!(copy.pending_target_decision().is_none());
        let fish = tokens(&copy);
        assert_eq!(fish.len(), 2);
        for token in fish {
            assert_eq!(counters(&copy, token, 1), 0);
        }
        object_in(&copy, Some(A), ZoneKind::Graveyard, PETS);
    }
}
