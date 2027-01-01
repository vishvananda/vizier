//! The same source deals damage and watches it. The resulting permission
//! applies only to the library successor, even with two other cards in exile.
use crate::common::{
    advance_quietly, issued, issued_payment, issued_payment_with_picks, region, submit,
};
use crate::damage_observation::{A, B, BEAR, FOREST, MOUNTAIN, activate, check, position};
use crate::knight::{object_in, resolve, root};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, Target};

const MATOC: &str = "bbe79ca2-8f05-4f1b-b5d3-84724d3eff3a";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

fn next_controller_main(game: &mut MagicEngine, id: &mut u64) {
    let mut opponent_turn = false;
    for _ in 0..160 {
        let result = advance_quietly(game, id);
        assert!(matches!(&result, MagicOutcome::Committed(_)), "{result:?}");
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        opponent_turn |= turn.normal_turn_player == B;
        if opponent_turn
            && turn.normal_turn_player == A
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            return;
        }
    }
    panic!("expected the controller's next first main phase");
}

fn play_and_check_expiry(mut game: MagicEngine) {
    let mut id = 3000;
    next_controller_main(&mut game, &mut id);
    check(&game, "next turn permission");
    let object = object_in(&game, None, ZoneKind::Exile, MEMNITE);
    let mut expired = game.clone();
    let mut later = id;
    next_controller_main(&mut expired, &mut later);
    let command = MagicCommand::CastSpell { object };
    let result = submit(&mut expired, &mut later, A, command.clone());
    assert!(matches!(&result, MagicOutcome::Rejected(_)));
    check(&expired, "expired permission");

    let result = issued(&mut game, &mut id, A, &command);
    if let MagicOutcome::SuspendedPayment(payment) = &result {
        let command_id = game.pending_command_id().unwrap();
        let paid = issued_payment(&mut game, payment, command_id);
        assert!(matches!(&paid, MagicOutcome::Committed(_)));
        id = command_id.0 + 1;
    } else {
        assert!(matches!(&result, MagicOutcome::Committed(_)));
    }
    resolve(&mut game, &mut id);
    object_in(&game, None, ZoneKind::Battlefield, MEMNITE);
    check(&game, "played from exile");
}

#[test]
fn damage_activation_pays_two_and_grants_one_play_in_both_roots() {
    let initial = position(
        include_str!("matoc.jsonl"),
        &[
            (MATOC, A, ZoneKind::Battlefield),
            (MOUNTAIN, A, ZoneKind::Battlefield),
            (BEAR, B, ZoneKind::Battlefield),
            (FOREST, A, ZoneKind::Graveyard),
            (MOUNTAIN, A, ZoneKind::Graveyard),
            (MEMNITE, A, ZoneKind::Library),
            (MEMNITE, A, ZoneKind::Library),
            (MEMNITE, A, ZoneKind::Library),
            (MEMNITE, A, ZoneKind::Library),
            (FOREST, B, ZoneKind::Library),
            (FOREST, B, ZoneKind::Library),
            (FOREST, B, ZoneKind::Library),
        ],
    );
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).unwrap();
        let mut id = 1000;
        let command = activate(&game, MATOC);
        let MagicOutcome::Suspended(decision) = issued(&mut game, &mut id, A, &command) else {
            panic!("expected Matoc target");
        };
        check(&game, "target");
        let source = object_in(&game, None, ZoneKind::Battlefield, MATOC);
        assert!(decision.choose_single(Target::Object(source)).is_none());
        let victim = object_in(&game, None, ZoneKind::Battlefield, BEAR);
        let command = decision.choose_single(Target::Object(victim)).unwrap();
        id = game.pending_command_id().unwrap().0;
        let MagicOutcome::SuspendedPayment(payment) = issued(&mut game, &mut id, A, &command) else {
            panic!("expected graveyard payment");
        };
        check(&game, "payment");
        assert_eq!(payment.sacrifices.len(), 2);
        let command_id = game.pending_command_id().unwrap();
        let result = issued_payment_with_picks(
            &mut game,
            &payment,
            command_id,
            &payment.sacrifices,
        );
        assert!(matches!(&result, MagicOutcome::Committed(_)));
        assert!(region(&game, A, ZoneKind::Graveyard).is_empty());
        check(&game, "paid");
        id = command_id.0 + 1;
        resolve(&mut game, &mut id);
        assert_eq!(region(&game, B, ZoneKind::Graveyard).len(), 1);
        check(&game, "lethal damage and trigger");
        let mut resumed = root(&game, viewer).unwrap();
        id = 2000;
        resolve(&mut resumed, &mut id);
        assert_eq!(region(&resumed, A, ZoneKind::Library).len(), 3);
        check(&resumed, "play permission");
        play_and_check_expiry(root(&resumed, viewer).unwrap());
    }
}
