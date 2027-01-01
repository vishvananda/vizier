//! CR 702.173 and 601.2. The alternative is elected before targets and paid afterward.
use crate::common::{issued, issued_payment_with_picks, region, view_roundtrip_and_root};
use crate::keyword_payments::{A, B, BEAR, ISLAND, attack, committed, puzzle, unblocked};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_magic_wire::state::{ModeId, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, Target};

const SOURCE: &str = include_str!("escape_detection.jsonl");
const SPELL: &str = "e16c5516-f73c-40c4-9ffa-39c6b2e92ab7";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const ASSASSIN: &str = "9ed6f28f-a3db-48c5-9ab0-b90a7fba5f57";

fn pending(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "freerunning", stage);
    }
}

fn pay_and_resolve(game: &mut MagicEngine) {
    let payment = game.pending_payment().expect("object payment");
    let crab = object_in(game, None, ZoneKind::Battlefield, CRAB);
    assert_eq!(payment.sacrifices, [crab]);
    let command = game.pending_command_id().unwrap();
    committed(&issued_payment_with_picks(game, &payment, command, &[crab]));
    let mut id = command.0 + 1;
    for viewer in [A, B] {
        let copy = root(game, viewer).expect("announced spell with paid return");
        object_in(&copy, Some(A), ZoneKind::Hand, CRAB);
        object_in(&copy, None, ZoneKind::Battlefield, BEAR);
        object_in(&copy, None, ZoneKind::Stack, SPELL);
    }
    resolve(game, &mut id);
    for viewer in [A, B] {
        let copy = root(game, viewer).expect("resolved spell");
        object_in(&copy, Some(A), ZoneKind::Hand, CRAB);
        object_in(&copy, Some(A), ZoneKind::Hand, ISLAND);
        object_in(&copy, Some(B), ZoneKind::Hand, BEAR);
        object_in(&copy, Some(A), ZoneKind::Graveyard, SPELL);
        assert_eq!(region(&copy, A, ZoneKind::Hand).len(), 2);
    }
}

fn cast(game: &mut MagicEngine) {
    let mut id = 100;
    let object = object_in(game, Some(A), ZoneKind::Hand, SPELL);
    let MagicOutcome::SuspendedModes(election) =
        issued(game, &mut id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("freerunning must be available");
    };
    pending(game, "election");
    assert_eq!(election.modes, [ModeId(1), ModeId(2)]);
    let command = election.choose_modes(vec![ModeId(2)]).unwrap();
    let MagicOutcome::Suspended(decision) = issued(game, &mut id, A, &command) else {
        panic!("target before payment");
    };
    pending(game, "target");
    let target = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let choice = decision.choose_single(Target::Object(target)).unwrap();
    assert!(matches!(
        issued(game, &mut id, A, &choice),
        MagicOutcome::SuspendedPayment(_)
    ));
    pending(game, "return");
    assert!(
        root_with_graph(game, A, |graph| {
            graph
                .pending_payment
                .as_mut()
                .unwrap()
                .offered_sacrifices
                .clear();
        })
        .is_err()
    );
    let mut payer = root(game, A).expect("restore pending return");
    pay_and_resolve(&mut payer);
    pay_and_resolve(game);
}

#[test]
fn freerunning_returns_only_a_controlled_blue_creature_before_resolution() {
    let (mut game, mut id) = puzzle(
        SOURCE,
        &[
            (SPELL, A, ZoneKind::Hand),
            (CRAB, A, ZoneKind::Battlefield),
            (ASSASSIN, A, ZoneKind::Battlefield),
            (BEAR, B, ZoneKind::Battlefield),
        ],
    );
    pending(&game, "initial");
    attack(&mut game, &mut id, ASSASSIN);
    unblocked(&mut game, &mut id);
    for viewer in [A, B] {
        assert!(
            root_with_graph(&game, viewer, |graph| {
                let actor = graph
                    .players
                    .iter_mut()
                    .find(|player| player.id == A)
                    .unwrap();
                let right = actor
                    .designations
                    .iter_mut()
                    .find(|entry| entry.kind.0 == 27)
                    .unwrap();
                right.slot = 1;
            })
            .is_err()
        );
        let mut copy = root(&game, viewer).expect("damage entitlement");
        cast(&mut copy);
    }
}
