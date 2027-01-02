//! The two choices of a paid exile, continued from recipient roots.
use crate::common::{advance_quietly, issued, issued_payment};
use crate::damage_observation::{A, B, FOREST, check, position};
use crate::knight::{object_in, root};
use vizier_magic_wire::state::{DecisionValue, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome};

const SAGA: &str = "cacda1c2-2fe8-40a3-89f3-38a835f10af3";
const HUMAN: &str = "b3b9a87d-cb95-435c-90b6-037406cab32e";
const ARTIFACT: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const DOCTOR: &str = "23af0a0a-1d12-47c7-b191-2bd3f84eea93";

fn answer(game: &MagicEngine) -> Option<MagicCommand> {
    if let Some(pending) = game.pending_value_decision() {
        return Some(MagicCommand::ChooseValue {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            value: DecisionValue::Bool(true),
        });
    }
    if let Some(pending) = game.pending_object_group_decision() {
        return pending.choose(vec![pending.candidates[0]]);
    }
    let pending = game.pending_object_choice_decision()?;
    pending.choose(pending.candidates[0])
}

/// Take one step of the game. Every choice takes its first answer.
fn step(game: &mut MagicEngine, id: &mut u64) {
    let outcome = if let Some(command) = answer(game) {
        *id = game.pending_command_id().unwrap().0;
        issued(game, id, A, &command)
    } else {
        advance_quietly(game, id)
    };
    assert!(!matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
}

fn count(game: &MagicEngine, kind: ZoneKind) -> usize {
    let context = game.state().active_flow_context().unwrap();
    let zone = context.location(kind, None).unwrap();
    context.objects_in(zone).unwrap().len()
}

fn done(game: &MagicEngine) -> bool {
    count(game, ZoneKind::Exile) > 0 && count(game, ZoneKind::Stack) == 0
}

#[test]
fn a_paid_exile_of_two_sets_continues_in_both_roots() {
    let mut cards = vec![
        (SAGA, A, ZoneKind::Hand),
        (HUMAN, A, ZoneKind::Battlefield),
        (ARTIFACT, A, ZoneKind::Battlefield),
        (DOCTOR, A, ZoneKind::Library),
    ];
    cards.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 5));
    cards.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Library), 3));
    cards.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Library), 3));
    let mut game = position(include_str!("fugitive_of_the_judoon.jsonl"), &cards);
    let mut id = 1000;
    let object = object_in(&game, Some(A), ZoneKind::Hand, SAGA);
    let command = MagicCommand::CastSpell { object };
    let outcome = issued(&mut game, &mut id, A, &command);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let command_id = game.pending_command_id().unwrap();
        issued_payment(&mut game, &payment, command_id);
        id = command_id.0 + 1;
    }
    for _ in 0..200 {
        if game.pending_object_group_decision().is_some()
            || game.pending_object_choice_decision().is_some()
        {
            break;
        }
        step(&mut game, &mut id);
    }
    check(&game, "first choice of the payment");
    // The other player waits for a choice that it cannot answer.
    for viewer in [A] {
        let mut game = root(&game, viewer).expect("recipient root at the payment");
        let mut id = 2000;
        for _ in 0..12 {
            if done(&game) {
                break;
            }
            step(&mut game, &mut id);
        }
        object_in(&game, None, ZoneKind::Battlefield, DOCTOR);
        check(&game, "paid");
    }
}
