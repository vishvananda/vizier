//! The payment is on the sacrifice trigger. A paid copy waits for a
//! future end step even when the sacrifice occurred in the end step.
use crate::common::{issued, issued_payment, pass, region};
use crate::departed_copy::{
    A, B, advance_to_end, check_name, check_wait, reject_forged_trigger, setup, tokens,
};
use crate::knight::{object_in, resolve, root};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, SimulationError,
};

const CARDS: &str = include_str!("esoteric_duplicator.jsonl");
const DUPLICATOR: &str = "0752fe67-9b8a-42c0-90e3-087d426b2f3b";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const STONE: &str = "c97361b5-af16-4a7b-af85-a429dbaf4ad2";

fn offer(artifact: &str, at_end: bool) -> MagicEngine {
    let mut rows = vec![(DUPLICATOR, A, ZoneKind::Battlefield, 0)];
    if artifact == STONE {
        rows.push((STONE, A, ZoneKind::Battlefield, 0));
    }
    rows.extend(std::iter::repeat_n(
        (ISLAND, A, ZoneKind::Battlefield, 0),
        4,
    ));
    let (mut game, mut id) = setup(CARDS, ISLAND, rows);
    if at_end {
        advance_to_end(&mut game, &mut id, A);
    }
    for viewer in [A, B] {
        root(&game, viewer).expect("initial root");
    }
    let activation = AbilityActivation {
        source: object_in(&game, None, ZoneKind::Battlefield, artifact),
        ability_ordinal: 1,
    };
    let outcome = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::ActivateAbility { activation },
    );
    let MagicOutcome::SuspendedPayment(activation_cost) = outcome else {
        panic!("activation payment expected")
    };
    let command = game.pending_command_id().unwrap();
    let result = issued_payment(&mut game, &activation_cost, command);
    assert!(matches!(&result, MagicOutcome::Committed(_)));
    id = command.0 + 1;
    for viewer in [A, B] {
        root(&game, viewer).expect("sacrifice trigger above the draw");
        reject_forged_trigger(&game, viewer);
    }
    assert!(matches!(
        &pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let result = pass(&mut game, &mut id);
    assert!(
        matches!(&result, MagicOutcome::SuspendedPayment(_)),
        "{result:?}"
    );
    assert_eq!(game.audit_delayed_trigger_effects().count(), 0);
    game
}

fn resume(game: &mut MagicEngine, pay: bool) {
    let pending = game.pending_payment().unwrap();
    assert_eq!(pending.player, A);
    let command = game.pending_command_id().unwrap();
    let result = if pay {
        issued_payment(game, &pending, command)
    } else {
        let mut id = command.0;
        issued(
            game,
            &mut id,
            A,
            &MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: ManaPaymentChoice::Cancel,
            },
        )
    };
    assert!(matches!(&result, MagicOutcome::Committed(_)), "{result:?}");
    let mut id = command.0 + 1;
    resolve(game, &mut id);
    assert_eq!(region(game, A, ZoneKind::Hand).len(), 1);
}

#[test]
fn paid_self_copy_and_decline_from_each_payment_root() {
    let pending = offer(DUPLICATOR, false);
    // The wait for a price is the payer's information.
    assert!(matches!(
        root(&pending, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut game = root(&pending, A).expect("pending payment");
    let mut declined = root(&pending, A).expect("pending payment to decline");
    resume(&mut declined, false);
    assert_eq!(declined.audit_delayed_trigger_effects().count(), 0);
    let mut id = 510;
    advance_to_end(&mut declined, &mut id, A);
    assert!(tokens(&declined).is_empty());
    resume(&mut game, true);
    check_wait(&game, A, |after, token| {
        check_name(after, token, "Esoteric Duplicator", A);
    });
}

#[test]
fn another_artifact_sacrificed_during_end_step_waits_for_opponents_end() {
    let mut game = offer(STONE, true);
    resume(&mut game, true);
    check_wait(&game, B, |after, token| {
        check_name(after, token, "Mind Stone", A);
    });
}
