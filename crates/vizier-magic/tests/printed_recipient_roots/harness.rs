//! The two printed harness costs and the conditional triggers they enable.
use crate::common::{
    advance_quietly, issued, issued_payment_with_picks, pass, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{HARNESSED_DESIGNATION, ObjectRole, PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, OpenDecision, PuzzleCard,
    PuzzleSetup, Target, TargetSelection, encode_reference_graph,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
pub(super) const SOUL: &str = "92cfba68-12f6-4f97-9187-0f6a39656a0f";
pub(super) const MIND: &str = "b175e826-09e8-4fae-9f2e-b902f95b282d";

fn fixture(source: &str, soul: bool, mind: bool) -> MagicEngine {
    let pack = wire_pack(source);
    let mut cards = Vec::new();
    let mut add = |name, owner, zone, tapped| {
        cards.push(PuzzleCard {
            definition: pack.id_for_oracle(name).unwrap(),
            owner,
            zone,
            tapped,
            plus_one_counters: 0,
            attached_to: None,
        });
    };
    for owner in [A, B] {
        for _ in 0..4 {
            add(CRAB, owner, ZoneKind::Library, false);
        }
    }
    if soul {
        add(SOUL, A, ZoneKind::Battlefield, false);
        add(MEMNITE, A, ZoneKind::Battlefield, false);
        add(BEAR, A, ZoneKind::Graveyard, false);
        add(CRAB, B, ZoneKind::Graveyard, false);
        add(SWAMP, A, ZoneKind::Graveyard, false);
        for _ in 0..7 {
            add(SWAMP, A, ZoneKind::Battlefield, false);
        }
    }
    if mind {
        add(MIND, A, ZoneKind::Battlefield, false);
        if !soul {
            add(BEAR, A, ZoneKind::Battlefield, true);
        }
        add(CRAB, B, ZoneKind::Battlefield, false);
        for _ in 0..6 {
            add(PLAINS, A, ZoneKind::Battlefield, false);
        }
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([204; 16]),
        [204; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        committed(&pass(&mut game, &mut id));
    }
    game
}

#[track_caller]
fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn status(game: &MagicEngine, oracle: &str) -> (bool, usize) {
    let source = permanent(game, oracle);
    let flow = game.state().active_flow_context().unwrap();
    let (_, object) = flow.objects().find(|(id, _)| *id == source).unwrap();
    let ObjectRole::Permanent(permanent) = &object.role else {
        panic!("expected permanent");
    };
    let marks = object
        .designations
        .iter()
        .filter(|record| record.kind == HARNESSED_DESIGNATION)
        .count();
    (permanent.tapped, marks)
}

fn resolve(game: &mut MagicEngine, id: &mut u64) {
    committed(&pass(game, id));
    committed(&pass(game, id));
}

fn harness(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let soul = oracle == SOUL;
    let (land, amount) = if soul { (SWAMP, 7) } else { (PLAINS, 6) };
    tap_mana(game, id, A, land, amount);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: permanent(game, oracle),
            ability_ordinal: 2,
        },
    };
    let start = issued(game, id, A, &command);
    let MagicOutcome::SuspendedPayment(payment) = start else {
        panic!("expected payment offer: {start:?}");
    };
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, oracle, "pay harness");
    }
    let picks = if soul {
        vec![permanent(game, MEMNITE)]
    } else {
        Vec::new()
    };
    let pending = game.pending_command_id().unwrap();
    committed(&issued_payment_with_picks(game, &payment, pending, &picks));
    *id = pending.0 + 1;
    assert_eq!(status(game, oracle), (true, 0));
    if soul {
        object_in(game, None, ZoneKind::Exile, MEMNITE);
    }
    for viewer in [A, B] {
        let mut stack = root(game, viewer).expect("paid ability on the stack");
        assert_eq!(status(&stack, oracle), (true, 0));
        resolve(&mut stack, &mut 100);
        assert_eq!(status(&stack, oracle), (true, 1));
    }
    resolve(game, id);
    assert_eq!(status(game, oracle), (true, 1));
}

fn until_trigger(game: &mut MagicEngine, id: &mut u64, step: StepKind) {
    for _ in 0..80 {
        if game.open_decision().is_some() {
            let flow = game.state().active_flow_context().unwrap();
            assert_eq!(flow.flow().turn.step, Some(step));
            assert_eq!(flow.flow().turn.normal_turn_player, A);
            return;
        }
        let outcome = advance_quietly(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("missing trigger");
}

fn choose(game: &mut MagicEngine, target: ObjectId, optional: bool, take: bool) {
    let Some(OpenDecision::Targets(pending)) = game.open_decision() else {
        panic!("expected trigger targets");
    };
    assert_eq!(pending.authority, A);
    let [group] = pending.groups.as_slice() else {
        panic!("expected one target group");
    };
    assert_eq!((group.minimum, group.maximum), (u32::from(!optional), 1));
    assert_eq!(group.legal_targets, [Target::Object(target)]);
    let command = MagicCommand::ChooseTargets {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        groups: vec![TargetSelection {
            group_id: group.id,
            targets: take.then_some(Target::Object(target)).into_iter().collect(),
            divisions: Vec::new(),
        }],
    };
    let mut id = game.pending_command_id().unwrap().0;
    committed(&issued(game, &mut id, A, &command));
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "harness", "trigger on stack");
    }
    resolve(game, &mut id);
}

fn reject_forgery(game: &MagicEngine, viewer: PlayerId) {
    for duplicate in [false, true] {
        let result = root_with_graph(game, viewer, |graph| {
            let marks = graph
                .battlefield
                .iter_mut()
                .map(|row| &mut row.designations)
                .find(|rows| rows.iter().any(|row| row.kind == HARNESSED_DESIGNATION))
                .unwrap();
            let mark = marks
                .iter_mut()
                .find(|mark| mark.kind == HARNESSED_DESIGNATION)
                .unwrap();
            if duplicate {
                let copy = mark.clone();
                marks.push(copy);
            } else {
                mark.slot = 1;
            }
            assert!(encode_reference_graph(graph).is_err());
        });
        assert!(result.is_err());
    }
}

pub(super) fn check(source: &str, oracle: &str) {
    let soul = oracle == SOUL;
    let initial = fixture(source, soul, !soul);
    for viewer in [A, B] {
        let mut before = root(&initial, viewer).expect("initial root");
        assert_eq!(status(&before, oracle), (false, 0));
        harness(&mut before, &mut 100, oracle);
        reject_forgery(&before, viewer);
        let mut after = root(&before, viewer).expect("harnessed root");
        assert_eq!(status(&after, oracle), (true, 1));
        let step = if soul {
            StepKind::Upkeep
        } else {
            StepKind::End
        };
        until_trigger(&mut after, &mut 200, step);
        for recipient in [A, B] {
            view_roundtrip_and_root(&after, recipient, oracle, "trigger targets");
        }
        let target = if soul {
            object_in(&after, Some(A), ZoneKind::Graveyard, BEAR)
        } else {
            permanent(&after, BEAR)
        };
        let take = soul || viewer == A;
        choose(&mut after, target, !soul, take);
        assert_eq!(permanent(&after, BEAR) != target, take);
        for recipient in [A, B] {
            let resolved = root(&after, recipient).expect("after trigger");
            assert_eq!(status(&resolved, BEAR), (!take, 0));
            assert_eq!(status(&resolved, oracle).1, 1);
        }
    }
}

pub(super) fn check_successor(source: &str) {
    let mut game = fixture(source, true, true);
    let mut id = 100;
    harness(&mut game, &mut id, SOUL);
    harness(&mut game, &mut id, MIND);
    until_trigger(&mut game, &mut id, StepKind::End);
    let stone = permanent(&game, SOUL);
    choose(&mut game, stone, true, true);
    assert_ne!(stone, permanent(&game, SOUL));
    for viewer in [A, B] {
        let copy = root(&game, viewer).expect("returned permanent");
        assert_eq!(status(&copy, SOUL), (false, 0));
        assert_eq!(status(&copy, MIND), (true, 1));
    }
}
