//! A called coin belongs to the delayed trigger, after combat damage.
use crate::common::{issued, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, MagicEventKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    BlockAssignment, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const EFREET: &str = "e5cd1024-ec1a-4df9-8bc6-ad2f3f443d06";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Combat {
    Attacking,
    Blocking,
    AttackerDies,
}

impl Combat {
    fn caller(self) -> PlayerId {
        if self == Self::Blocking { B } else { A }
    }

    fn opponent(self) -> PlayerId {
        if self == Self::Blocking { A } else { B }
    }
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn fixture(combat: Combat) -> MagicEngine {
    let pack = wire_pack(include_str!("fickle_efreet.jsonl"));
    let mut cards = Vec::new();
    let mut add = |owner, oracle, zone| {
        cards.push(PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        });
    };
    add(combat.caller(), EFREET, ZoneKind::Battlefield);
    match combat {
        Combat::Attacking => {}
        Combat::Blocking => add(A, MEMNITE, ZoneKind::Battlefield),
        Combat::AttackerDies => add(B, BEARS, ZoneKind::Battlefield),
    }
    for player in [A, B] {
        for _ in 0..3 {
            add(player, FOREST, ZoneKind::Library);
        }
    }
    MagicEngine::new_puzzle(
        MatchId([92; 16]),
        [92; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn declaration(game: &mut MagicEngine, id: &mut u64, step: StepKind) {
    for _ in 0..24 {
        let context = game.state().active_flow_context().unwrap();
        if !matches!(context.flow().priority, PriorityState::Window { .. }) {
            assert_eq!(context.flow().turn.step, Some(step));
            return;
        }
        committed(&pass(game, id));
    }
    panic!("missing combat declaration");
}

fn check_source(game: &MagicEngine, combat: Combat, controller: PlayerId) {
    if combat == Combat::AttackerDies {
        object_in(game, Some(A), ZoneKind::Graveyard, EFREET);
    } else {
        let creature = game
            .current_characteristics(permanent(game, EFREET))
            .unwrap();
        assert_eq!(creature.controller, Some(controller));
    }
}

fn flips(game: &MagicEngine) -> Vec<(PlayerId, bool, bool)> {
    let mut result = Vec::new();
    for event in game.batches().iter().flat_map(|batch| &batch.events) {
        if let MagicEventKind::CalledCoinFlip(flip) = &event.kind {
            result.push((flip.player, flip.call_heads, flip.heads()));
        }
    }
    result
}

fn declare(game: &mut MagicEngine, id: &mut u64, combat: Combat) {
    declaration(game, id, StepKind::DeclareAttackers);
    let attacker = permanent(
        game,
        if combat == Combat::Blocking {
            MEMNITE
        } else {
            EFREET
        },
    );
    let attack = MagicCommand::DeclareAttackers {
        attackers: vec![attacker],
        defender: B,
        attacker_defenders: Vec::new(),
        bands: Vec::new(),
    };
    committed(&issued(game, id, A, &attack));
    declaration(game, id, StepKind::DeclareBlockers);
    let blocks = match combat {
        Combat::Attacking => Vec::new(),
        Combat::Blocking | Combat::AttackerDies => {
            let blocker = permanent(
                game,
                if combat == Combat::Blocking {
                    EFREET
                } else {
                    BEARS
                },
            );
            vec![BlockAssignment { blocker, attacker }]
        }
    };
    committed(&issued(
        game,
        id,
        B,
        &MagicCommand::DeclareBlockers { blocks },
    ));
    for _ in 0..12 {
        if game.state().active_flow_context().unwrap().flow().turn.step
            == Some(StepKind::CombatDamage)
        {
            assert!(flips(game).is_empty());
            check_source(game, combat, combat.caller());
            return;
        }
        committed(&pass(game, id));
    }
    panic!("missing damage step");
}

fn answer(game: &mut MagicEngine, actor: PlayerId, value: DecisionValue) -> MagicOutcome {
    let pending = game.pending_value_decision().unwrap();
    assert_eq!(pending.authority, actor);
    assert_eq!(pending.player, actor);
    let command = MagicCommand::ChooseValue {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        value,
    };
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, actor, &command)
}

fn choice_root(game: &MagicEngine, combat: Combat, stage: &str) -> MagicEngine {
    view_roundtrip_and_root(game, combat.opponent(), EFREET, stage);
    root(game, combat.caller()).expect("authority can continue its private decision")
}

fn branches(game: &MagicEngine, combat: Combat) {
    let caller = combat.caller();
    let opponent = combat.opponent();
    let waiting = choice_root(game, combat, "call");
    let pending = waiting.pending_value_decision().unwrap();
    assert_eq!(
        pending.candidates,
        [DecisionValue::Bool(false), DecisionValue::Bool(true)]
    );
    let mut landed = None;
    for heads in [false, true] {
        let mut branch = waiting.clone();
        let outcome = answer(&mut branch, caller, DecisionValue::Bool(heads));
        assert!(
            matches!(
                &outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "{outcome:?}"
        );
        let recorded = flips(&branch);
        let [(player, prediction, result)] = recorded.as_slice() else {
            panic!("the call must commit one flip");
        };
        assert_eq!((*player, *prediction), (caller, heads));
        assert_eq!(*landed.get_or_insert(*result), *result);
        let controller = if heads == *result {
            committed(&outcome);
            caller
        } else {
            let pending = branch
                .pending_value_decision()
                .expect("opponent after loss");
            assert_eq!(pending.candidates, [DecisionValue::Player(opponent)]);
            check_source(&branch, combat, caller);
            branch = choice_root(&branch, combat, "opponent");
            committed(&answer(
                &mut branch,
                caller,
                DecisionValue::Player(opponent),
            ));
            opponent
        };
        assert!(branch.open_decision().is_none());
        check_source(&branch, combat, controller);
        for viewer in [A, B] {
            let mut after = root(&branch, viewer).expect("resolved control");
            let mut id = 500;
            committed(&pass(&mut after, &mut id));
            committed(&pass(&mut after, &mut id));
            check_source(&after, combat, controller);
        }
    }
}

fn exercise(combat: Combat) {
    let initial = fixture(combat);
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).expect("initial battlefield");
        let mut id = 100;
        declare(&mut game, &mut id, combat);
        let mut scheduled = root(&game, viewer).expect("registered trigger after damage");
        for _ in 0..10 {
            if scheduled.pending_value_decision().is_some() {
                break;
            }
            let outcome = pass(&mut scheduled, &mut id);
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
                ),
                "{outcome:?}"
            );
        }
        assert_eq!(
            scheduled
                .state()
                .active_flow_context()
                .unwrap()
                .flow()
                .turn
                .step,
            Some(StepKind::EndOfCombat)
        );
        assert!(flips(&scheduled).is_empty());
        branches(&scheduled, combat);
    }
}

#[test]
fn attack_calls_after_damage_in_both_roots() {
    exercise(Combat::Attacking);
}

#[test]
fn blocker_calls_and_selects_attacking_player_only_on_loss() {
    exercise(Combat::Blocking);
}

#[test]
fn departed_attacker_still_flips_without_transferring_the_card() {
    exercise(Combat::AttackerDies);
}
