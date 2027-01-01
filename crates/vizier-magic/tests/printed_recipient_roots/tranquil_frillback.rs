//! Bounded green payment, ordered mode execution and graveyard ownership.
use crate::common::{issued, issued_payment, region};
use crate::knight::{object_in, resolve};
use crate::repeated_mana::{
    A, B, BEAR, both, check_prompt, chooser, committed, life, modes, pay_twice, position,
    resolve_both, resume,
};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicCommand, MagicOutcome, Target};

const SOURCE: &str = include_str!("tranquil_frillback.jsonl");
const FRILLBACK: &str = "e87a4461-f3d1-443f-ad4c-dba91a993809";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

#[test]
fn green_payments_gate_graveyard_and_life_modes() {
    let (mut game, mut id) = position(
        SOURCE,
        &[
            (FRILLBACK, A, ZoneKind::Hand),
            (MEMNITE, B, ZoneKind::Battlefield),
            (BEAR, B, ZoneKind::Graveyard),
        ],
        7,
    );
    let object = object_in(&game, Some(A), ZoneKind::Hand, FRILLBACK);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let command = game.pending_command_id().unwrap();
        committed(&issued_payment(&mut game, &payment, command));
        id = command.0 + 1;
    } else {
        committed(&outcome);
    }
    both(&game);
    resolve(&mut game, &mut id);
    pay_twice(&mut game, &mut id);
    check_prompt(&game);
    modes(&mut game, &[3, 2]);
    let mut copy = chooser(&game);
    for engine in [&mut copy, &mut game] {
        let target = engine.pending_target_decision().unwrap();
        committed(&resume(
            engine,
            &target.choose_single(Target::Player(B)).unwrap(),
        ));
    }
    resolve_both(&game, (24, 20));
    resolve(&mut game, &mut 1_000);
    assert_eq!(life(&game, A), 24);
    assert!(region(&game, B, ZoneKind::Graveyard).is_empty());
    object_in(&game, None, ZoneKind::Exile, BEAR);
    object_in(&game, None, ZoneKind::Battlefield, MEMNITE);
    both(&game);
}
