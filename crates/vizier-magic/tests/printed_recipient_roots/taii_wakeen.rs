//! Recover the announced increase, the resulting lethal hit and its draw.
use crate::common::{issued, issued_payment, region};
use crate::damage_observation::{A, B, FOREST, MOUNTAIN, activate, check, position};
use crate::knight::{object_in, resolve, root};
use vizier_core::CheckedI64;
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, Target};

const TAII: &str = "17327d50-be12-423d-9d37-d6bae519f50c";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";

fn pay_and_resolve(game: &mut MagicEngine, answer: &MagicCommand) {
    let mut id = game.pending_command_id().unwrap().0;
    let MagicOutcome::SuspendedPayment(payment) = issued(game, &mut id, A, answer) else {
        panic!("expected payment");
    };
    check(game, "payment");
    let command_id = game.pending_command_id().unwrap();
    let result = issued_payment(game, &payment, command_id);
    assert!(matches!(&result, MagicOutcome::Committed(_)));
    check(game, "paid");
    id = command_id.0 + 1;
    resolve(game, &mut id);
}

#[test]
fn announced_increase_and_lethal_draw_continue_in_both_roots() {
    let mut cards = vec![
        (TAII, A, ZoneKind::Battlefield),
        (CRAB, B, ZoneKind::Battlefield),
        (SHOCK, A, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Library),
        (FOREST, A, ZoneKind::Library),
        (FOREST, B, ZoneKind::Library),
    ];
    cards.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 5));
    let initial = position(include_str!("taii_wakeen.jsonl"), &cards);
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).unwrap();
        let mut id = 1000;
        let command = activate(&game, TAII);
        let MagicOutcome::SuspendedVariables(decision) = issued(&mut game, &mut id, A, &command)
        else {
            panic!("expected announced X");
        };
        check(&game, "announce X");
        let answer = decision.choose_x(CheckedI64::new(4)).unwrap();
        pay_and_resolve(&mut game, &answer);
        check(&game, "noncombat damage increase");
        let mut resumed = root(&game, viewer).unwrap();
        let object = object_in(&resumed, Some(A), ZoneKind::Hand, SHOCK);
        let command = MagicCommand::CastSpell { object };
        id = 2000;
        let MagicOutcome::Suspended(decision) = issued(&mut resumed, &mut id, A, &command) else {
            panic!("expected Shock target");
        };
        check(&resumed, "damage target");
        let victim = object_in(&resumed, None, ZoneKind::Battlefield, CRAB);
        let answer = decision.choose_single(Target::Object(victim)).unwrap();
        pay_and_resolve(&mut resumed, &answer);
        assert_eq!(region(&resumed, B, ZoneKind::Graveyard).len(), 1);
        assert!(region(&resumed, A, ZoneKind::Hand).is_empty());
        check(&resumed, "damage trigger after lethal damage");
        let mut drawing = root(&resumed, viewer).unwrap();
        id = 3000;
        resolve(&mut drawing, &mut id);
        assert_eq!(region(&drawing, A, ZoneKind::Hand).len(), 1);
        check(&drawing, "drawn card");
    }
}
