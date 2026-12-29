//! Controls for the temporary cast permission and cast-granted fight.
use super::*;

fn pending_entry(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..8 {
        if game.pending_target_decision().is_some() {
            return;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "Dinosaur entry: {outcome:?}"
        );
    }
    panic!("granted entry target")
}

fn choose_bear(game: &mut MagicEngine, id: &mut u64) {
    let decision = game.pending_target_decision().expect("entry target");
    assert_eq!(decision.authority, A);
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let command = decision.choose_single(Target::Object(bear)).unwrap();
    let mut wrong = game.clone();
    let before = wrong.state().clone();
    let mut wrong_id = wrong.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(&mut wrong, &mut wrong_id, B, command.clone()),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(wrong.state(), &before);
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, id, A, &command),
        MagicOutcome::Committed(_)
    ));
}

fn cast_target_issued(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    spell: &str,
    target: vizier_core::ObjectId,
) {
    let object = object_in(game, Some(player), ZoneKind::Hand, spell);
    let result = issued(game, id, player, &MagicCommand::CastSpell { object });
    let MagicOutcome::Suspended(choice) = result else {
        panic!("targeted instant: {result:?}")
    };
    let command = choice.choose_single(Target::Object(target)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    match issued(game, id, player, &command) {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            let pending = game.pending_command_id().unwrap();
            issued_payment(game, &payment, pending);
            *id = pending.0 + 1;
        }
        result => panic!("targeted instant payment: {result:?}"),
    }
}

fn prepared() -> MagicEngine {
    let mut game = initial();
    let mut id = 1000;
    after_death(&mut game, &mut id);
    game
}

#[test]
fn printed_hatchling_opponent_cannot_use_permission() {
    let native = prepared();
    for origin in [None, Some(A), Some(B)] {
        let mut game = match origin {
            None => native.clone(),
            Some(viewer) => root(&native, viewer).expect("permission root"),
        };
        let mut id = 3000;
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        tap_mana(&mut game, &mut id, B, FOREST, 2);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "hatchling", "opponent priority");
        }
        let card = object_in(&game, Some(B), ZoneKind::Hand, HATCHLING);
        let before = game.state().clone();
        let result = submit(
            &mut game,
            &mut id,
            B,
            MagicCommand::CastSpell { object: card },
        );
        assert!(matches!(result, MagicOutcome::Rejected(_)), "{result:?}");
        assert_eq!(game.state(), &before);
        object_in(&game, Some(B), ZoneKind::Hand, HATCHLING);
    }
}

#[test]
fn printed_hatchling_removed_target_prevents_fight() {
    let native = prepared();
    for origin in [None, Some(A), Some(B)] {
        let mut game = match origin {
            None => native.clone(),
            Some(viewer) => root(&native, viewer).expect("permission root"),
        };
        let mut id = 4000;
        cast_dinosaur(&mut game, &mut id);
        pending_entry(&mut game, &mut id);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "hatchling", "target authority");
        }
        choose_bear(&mut game, &mut id);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "hatchling", "fight on stack");
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        tap_mana(&mut game, &mut id, B, SWAMP, 3);
        let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
        cast_target_issued(&mut game, &mut id, B, MURDER, bear);
        resolve(&mut game, &mut id);
        object_in(&game, Some(B), ZoneKind::Graveyard, BEAR);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "hatchling", "fight target removed");
        }
        resolve(&mut game, &mut id);
        assert!(
            game.pending_value_decision().is_none(),
            "illegal target cannot offer a fight"
        );
        assert!(
            game.project(A).stack.is_empty(),
            "fight ability left the stack"
        );
        object_in(&game, None, ZoneKind::Battlefield, HATCHLING);
        assert_eq!(region(&game, A, ZoneKind::Graveyard).len(), 2);
        assert_eq!(region(&game, B, ZoneKind::Graveyard).len(), 2);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "hatchling", "invalidated fight resolved");
        }
    }
}

fn decline_fight(game: &mut MagicEngine, id: &mut u64) {
    choose_bear(game, id);
    choose_optional_fight(game, id, false);
}

#[test]
fn printed_hatchling_blinked_dinosaur_was_not_cast_again() {
    let native = prepared();
    for origin in [None, Some(A), Some(B)] {
        let mut game = match origin {
            None => native.clone(),
            Some(viewer) => root(&native, viewer).expect("permission root"),
        };
        let mut id = 5000;
        cast_dinosaur(&mut game, &mut id);
        pending_entry(&mut game, &mut id);
        decline_fight(&mut game, &mut id);
        assert!(game.project(A).stack.is_empty());
        object_in(&game, None, ZoneKind::Battlefield, HATCHLING);
        object_in(&game, None, ZoneKind::Battlefield, BEAR);
        let before = object_in(&game, None, ZoneKind::Battlefield, HATCHLING);
        tap_mana(&mut game, &mut id, A, PLAINS, 2);
        cast_target_issued(&mut game, &mut id, A, FLICKER, before);
        resolve(&mut game, &mut id);
        let returned = object_in(&game, None, ZoneKind::Battlefield, HATCHLING);
        assert_ne!(returned, before, "blink returns a new object");
        assert!(game.pending_target_decision().is_none());
        assert!(game.pending_value_decision().is_none());
        assert!(game.pending_object_choice_decision().is_none());
        assert!(
            game.project(A).stack.is_empty(),
            "return without a cast grants no entry trigger"
        );
        object_in(&game, None, ZoneKind::Battlefield, BEAR);
        assert!(region(&game, B, ZoneKind::Graveyard).is_empty());
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "hatchling", "uncast return");
            let recipient = root(&game, viewer).expect("uncast return root");
            object_in(&recipient, None, ZoneKind::Battlefield, HATCHLING);
            object_in(&recipient, None, ZoneKind::Battlefield, BEAR);
            assert!(recipient.project(viewer).stack.is_empty());
            assert!(region(&recipient, B, ZoneKind::Graveyard).is_empty());
        }
    }
}
