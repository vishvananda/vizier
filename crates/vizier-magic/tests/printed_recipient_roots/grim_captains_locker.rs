//! A fixed escape cost and the independent surveil activation.
use crate::common;
use crate::graveyard_grants::{
    A, B, BEAR, MEMNITE, SWAMP, activate, committed, fixture, next_main, pay, resolve, views,
};
use crate::knight::{object_in, root};
use vizier_magic_wire::state::ZoneKind::{Battlefield, Exile, Graveyard, Library};
use vizier_magic_wire::{MagicCommand, MagicOutcome};

const LOCKER: &str = "29931e18-9dac-46fe-b9a4-72d838d79882";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SOURCE: &str = include_str!("grim_captains_locker.jsonl");

#[test]
fn escape_uses_the_granted_price_and_four_other_cards() {
    let mut rows = vec![
        (LOCKER, A, Battlefield),
        (MEMNITE, A, Graveyard),
        (BEAR, B, Graveyard),
    ];
    rows.extend(std::iter::repeat_n((FOREST, A, Graveyard), 4));
    rows.extend(std::iter::repeat_n((SWAMP, A, Battlefield), 4));
    let (mut game, mut id) = fixture(SOURCE, rows);
    let locker = object_in(&game, None, Battlefield, LOCKER);
    committed(&common::issued(&mut game, &mut id, A, &activate(locker, 1)));
    views(&game);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).unwrap();
        let mut step = id;
        let object = object_in(&branch, Some(A), Graveyard, MEMNITE);
        let command = MagicCommand::CastSpell { object };
        let outcome = common::issued(&mut branch, &mut step, A, &command);
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("expected escape payment");
        };
        assert!(!payment.sacrifices.contains(&object));
        views(&branch);
        pay(&mut branch, &mut step, 4);
        assert!(common::region(&branch, A, Graveyard).is_empty());
        object_in(&branch, None, Exile, FOREST);
        object_in(&branch, Some(B), Graveyard, BEAR);
        resolve(&mut branch, &mut step);
        object_in(&branch, None, Battlefield, MEMNITE);
    }

    // Return to the same player's main phase with all costs still payable.
    next_main(&mut game, &mut id, A);
    next_main(&mut game, &mut id, B);
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).unwrap();
        let object = object_in(&branch, Some(A), Graveyard, MEMNITE);
        let mut step = id;
        assert!(matches!(
            common::submit(
                &mut branch,
                &mut step,
                A,
                MagicCommand::CastSpell { object }
            ),
            MagicOutcome::Rejected(_)
        ));
    }
}

#[test]
fn surveil_one_keeps_or_moves_the_inspected_card() {
    let (mut game, mut id) = fixture(SOURCE, vec![(LOCKER, A, Battlefield)]);
    let locker = object_in(&game, None, Battlefield, LOCKER);
    committed(&common::issued(&mut game, &mut id, A, &activate(locker, 0)));
    committed(&common::pass(&mut game, &mut id));
    assert!(matches!(
        common::pass(&mut game, &mut id),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
    common::view_roundtrip_and_root(&game, B, "surveil", "private wait");
    for move_card in [true, false] {
        let mut branch = root(&game, A).unwrap();
        let pending = branch.pending_object_choice_decision().unwrap();
        assert_eq!(pending.authority, A);
        let before = common::region(&branch, A, Library);
        let selected = if move_card {
            *before.last().unwrap()
        } else {
            pending.source
        };
        let command = pending.choose(selected).unwrap();
        let mut step = branch.pending_command_id().unwrap().0;
        committed(&common::issued(&mut branch, &mut step, A, &command));
        let moved = usize::from(move_card);
        assert_eq!(common::region(&branch, A, Graveyard).len(), moved);
        assert_eq!(
            common::region(&branch, A, Library).len(),
            before.len() - moved
        );
        views(&branch);
    }
}

const SUBJECT: &str = "00000000-0000-4000-8000-000000007878";

fn two_prices(others: &str) -> (vizier_magic_wire::MagicEngine, u64) {
    let text = format!("Escape—{{1}}, Exile {others} from your graveyard.");
    let control = serde_json::json!({
        "oracle_id": SUBJECT,
        "name": "Escape Price Control",
        "layout": "normal",
        "type_line": "Creature — Bear",
        "mana_cost": "{2}",
        "oracle_text": text,
        "power": "2",
        "toughness": "2",
        "keywords": ["Escape"]
    });
    let mut rows = vec![(LOCKER, A, Battlefield), (SUBJECT, A, Graveyard)];
    rows.extend(std::iter::repeat_n((FOREST, A, Graveyard), 4));
    rows.extend(std::iter::repeat_n((SWAMP, A, Battlefield), 4));
    let (mut game, mut id) = fixture(&format!("{SOURCE}{control}\n"), rows);
    let locker = object_in(&game, None, Battlefield, LOCKER);
    committed(&common::issued(&mut game, &mut id, A, &activate(locker, 1)));
    resolve(&mut game, &mut id);
    (game, id)
}

/// Announce the escape. The caster sees the printed price only when `printed`
/// tells that it can be paid, and sees the granted price in every case.
fn announce(game: &mut vizier_magic_wire::MagicEngine, id: &mut u64, printed: bool) {
    let object = object_in(game, Some(A), Graveyard, SUBJECT);
    let cast = MagicCommand::CastSpell { object };
    let outcome = common::issued(game, id, A, &cast);
    assert!(matches!(outcome, MagicOutcome::SuspendedModes(_)));
    let decision = game.pending_mode_decision().unwrap();
    assert_eq!(decision.authority, A);
    assert_eq!(decision.modes.len(), 2);
    let labels = game.project(A).mode.unwrap().labels;
    let price = labels.get(&decision.modes[0].0);
    assert_eq!(price.is_some(), printed);
    assert!(price.is_none_or(|label| label.contains("{1}")));
    assert!(labels[&decision.modes[1].0].contains("{3}{B}"));
    assert!(game.project(B).mode.is_none());
    views(game);
}

#[test]
fn printed_and_granted_escape_keep_separate_payments() {
    let (game, id) = two_prices("one other card");
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).unwrap();
        let mut step = id;
        announce(&mut branch, &mut step, true);
        let mut chooser = root(&branch, A).unwrap();
        let pending = chooser.pending_mode_decision().unwrap();
        let mut command_id = chooser.pending_command_id().unwrap().0;
        let invalid = MagicCommand::ChooseModes {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            modes: pending.modes.clone(),
        };
        let before = chooser.state().canonical_hash();
        assert!(matches!(
            common::submit(&mut chooser, &mut command_id, A, invalid),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(chooser.state().canonical_hash(), before);
        assert_eq!(chooser.pending_mode_decision().unwrap(), pending);

        for (mode, count) in pending.modes.iter().zip([1, 4]) {
            let mut chosen = chooser.clone();
            let mut id = command_id;
            let choice = pending.choose_modes(vec![*mode]).unwrap();
            let outcome = common::issued(&mut chosen, &mut id, A, &choice);
            assert!(matches!(outcome, MagicOutcome::SuspendedPayment(_)));
            views(&chosen);
            let mut payer = root(&chosen, A).unwrap();
            let payment = payer.pending_payment().unwrap();
            let command = payer.pending_command_id().unwrap();
            assert_eq!(payment.sacrifices.len(), 4);
            let crossed = MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: vizier_magic_wire::ManaPaymentChoice::AutoPay {
                    sacrifices: payment.sacrifices[..5 - count].to_vec(),
                },
            };
            let mut probe = payer.clone();
            let mut probe_id = command.0;
            let before = probe.state().canonical_hash();
            assert!(matches!(
                common::submit(&mut probe, &mut probe_id, A, crossed),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(probe.state().canonical_hash(), before);
            assert_eq!(probe.pending_payment().unwrap(), payment);
            committed(&common::issued_payment_with_picks(
                &mut payer,
                &payment,
                command,
                &payment.sacrifices[..count],
            ));
            assert_eq!(common::region(&payer, A, Graveyard).len(), 4 - count);
            let battlefield = payer.project(A).battlefield;
            // The Locker and exactly the Swamps needed by this election.
            assert_eq!(
                battlefield.iter().filter(|row| row.tapped).count(),
                1 + count
            );
            views(&payer);
            let mut next = command.0 + 1;
            resolve(&mut payer, &mut next);
            object_in(&payer, None, Battlefield, SUBJECT);
        }
    }
}

#[test]
fn granted_escape_remains_available_when_printed_exile_count_is_too_high() {
    let (mut game, mut id) = two_prices("five other cards");
    announce(&mut game, &mut id, false);
    let pending = game.pending_mode_decision().unwrap();
    id = game.pending_command_id().unwrap().0;
    let printed = pending.choose_modes(vec![pending.modes[0]]).unwrap();
    assert!(matches!(
        common::issued(&mut game, &mut id, A, &printed),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(game.pending_mode_decision().unwrap(), pending);
    let granted = pending.choose_modes(vec![pending.modes[1]]).unwrap();
    assert!(matches!(
        common::issued(&mut game, &mut id, A, &granted),
        MagicOutcome::SuspendedPayment(_)
    ));
    pay(&mut game, &mut id, 4);
    resolve(&mut game, &mut id);
    object_in(&game, None, Battlefield, SUBJECT);
}
