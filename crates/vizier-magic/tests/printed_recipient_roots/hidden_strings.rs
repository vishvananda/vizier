//! Hidden Strings asks to tap or untap and then to encode itself (CR 702.99a).
use crate::common::{pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const STRINGS: &str = "a50737d7-dd2d-40da-817c-f913f76b5011";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ELVES: &str = "68954295-54e3-4303-a6bc-fc4547a4e3a3";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

/// The game that waits at the first tap or untap question.
fn asking() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("hidden_strings-sources.jsonl"));
    let mut rows = vec![
        (STRINGS, A, ZoneKind::Hand),
        (BEARS, B, ZoneKind::Battlefield),
        (BEARS, A, ZoneKind::Battlefield),
        (ELVES, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
    ];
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
    let mut game = MagicEngine::new_puzzle(MatchId([113; 16]), [113; 32], pack, &setup).unwrap();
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
    tap_mana(&mut game, &mut id, A, ISLAND, 2);
    let spell = object_in(&game, Some(A), ZoneKind::Hand, STRINGS);
    let targets = [
        object_in(&game, None, ZoneKind::Battlefield, ELVES),
        // The first of the two Bears is the opponent's.
        object_in(&game, None, ZoneKind::Battlefield, BEARS),
    ];
    let MagicOutcome::Suspended(choice) = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("targets of Hidden Strings")
    };
    let command = MagicCommand::ChooseTargets {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        groups: choice
            .groups
            .iter()
            .zip(targets)
            .map(|(group, target)| TargetSelection {
                group_id: group.id,
                targets: vec![Target::Object(target)],
                divisions: Vec::new(),
            })
            .collect(),
    };
    id = game.pending_command_id().expect("pending cast").0;
    let outcome = submit(&mut game, &mut id, A, command);
    crate::common::finish_payment(&mut game, &mut id, outcome);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    // The question can follow a commit, so the outcome does not carry it.
    let asked = pass(&mut game, &mut id);
    assert!(game.pending_value_decision().is_some(), "{asked:?}");
    (game, id)
}

/// Taps the first target, declines to tap the second and untaps it.
fn answer(game: &mut MagicEngine) {
    for value in [true, false, true] {
        let choice = game.pending_value_decision().expect("tap or untap");
        let mut id = game.pending_command_id().expect("pending resolution").0;
        let command = MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Bool(value),
        };
        submit(game, &mut id, choice.player, command);
    }
}

/// The definitions of the creatures that the encoding offers.
fn offered(game: &MagicEngine) -> Vec<vizier_core::CardDefId> {
    let choice = game
        .pending_object_choice_decision()
        .expect("creature to encode on");
    let context = game.state().active_flow_context().unwrap();
    let mut definitions: Vec<_> = choice
        .candidates
        .iter()
        .map(|&candidate: &ObjectId| {
            context
                .objects()
                .find(|(object, _)| *object == candidate)
                .and_then(|(_, state)| state.representation.card_like())
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                .expect("printed candidate")
        })
        .collect();
    definitions.sort_unstable();
    definitions
}

#[test]
fn printed_hidden_strings_rebuilds_the_tap_question_and_the_encoding() {
    let (mut game, _) = asking();
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "hidden-strings", "first tap question");
    }
    let mut copy = root(&game, A).expect("root of the caster");
    answer(&mut game);
    answer(&mut copy);
    let creatures = offered(&game);
    assert_eq!(creatures.len(), 2);
    assert_eq!(offered(&copy), creatures);
}
