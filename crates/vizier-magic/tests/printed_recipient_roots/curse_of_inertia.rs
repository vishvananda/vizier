//! Curse of Inertia asks the attacking player, who does not control the
//! ability, to tap or untap (CR 603.2 and 608.2d).
use crate::common::{advance_quietly, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    DecisionValue, ObjectRole, PhaseKind, PriorityState, StepKind, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CURSE: &str = "0bbeb0ee-647b-43d3-91b3-6869d5ccb8b8";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn choose(game: &mut MagicEngine, id: &mut u64, target: Target) {
    let choice = game.pending_target_decision().expect("target choice");
    let command = MagicCommand::ChooseTargets {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        groups: vec![TargetSelection {
            group_id: choice.groups[0].id,
            targets: vec![target],
            divisions: Vec::new(),
        }],
    };
    *id = game.pending_command_id().expect("pending command").0;
    let outcome = submit(game, id, choice.player, command);
    crate::common::finish_payment(game, id, outcome);
}

/// The game in which B attacked A, who is enchanted by its own Curse, and B
/// is asked to tap or untap.
fn asking() -> MagicEngine {
    let pack = wire_pack(include_str!("curse_of_inertia-sources.jsonl"));
    let mut rows = vec![
        (CURSE, A, ZoneKind::Hand),
        (BEARS, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 3));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("fixture card"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let mut game = MagicEngine::new_puzzle(MatchId([117; 16]), [117; 32], pack, &setup).unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, ISLAND, 3);
    let curse = object_in(&game, Some(A), ZoneKind::Hand, CURSE);
    submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: curse },
    );
    choose(&mut game, &mut id, Target::Player(A));
    for _ in 0..2 {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.normal_turn_player != B || turn.step != Some(StepKind::DeclareAttackers)
    } {
        assert!(matches!(
            advance_quietly(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    let bears = object_in(&game, None, ZoneKind::Battlefield, BEARS);
    assert!(!matches!(
        game.state().active_flow_context().unwrap().flow().priority,
        PriorityState::Window { .. }
    ));
    let attack = submit(
        &mut game,
        &mut id,
        B,
        MagicCommand::DeclareAttackers {
            attacker_defenders: vec![],
            attackers: vec![bears],
            defender: A,
            bands: vec![],
        },
    );
    assert!(matches!(attack, MagicOutcome::Committed(_)), "{attack:?}");
    choose(&mut game, &mut id, Target::Object(bears));
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    // The question can follow a commit, so the outcome does not carry it.
    let asked = pass(&mut game, &mut id);
    assert!(game.pending_value_decision().is_some(), "{asked:?}");
    game
}

/// Declines to tap and untaps the attacker.
fn answer(game: &mut MagicEngine) {
    for value in [false, true] {
        let choice = game.pending_value_decision().expect("tap or untap");
        assert_eq!(choice.player, B, "the attacking player decides");
        let mut id = game.pending_command_id().expect("pending resolution").0;
        let command = MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Bool(value),
        };
        submit(game, &mut id, choice.player, command);
    }
}

fn attacker_is_tapped(game: &MagicEngine) -> bool {
    let bears = object_in(game, None, ZoneKind::Battlefield, BEARS);
    let context = game.state().active_flow_context().unwrap();
    context
        .objects()
        .find(|(object, _)| *object == bears)
        .is_some_and(|(_, state)| {
            matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped)
        })
}

#[test]
fn printed_curse_of_inertia_rebuilds_the_question_of_the_attacker() {
    let mut game = asking();
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "curse-of-inertia", "first tap question");
    }
    let mut copy = root(&game, B).expect("root of the attacker");
    answer(&mut game);
    answer(&mut copy);
    assert!(!attacker_is_tapped(&game));
    assert!(!attacker_is_tapped(&copy));
}
