//! A snapshot of the controller’s Horrors at entry and again at upkeep.
use crate::common::{advance_quietly, issued};
use crate::knight::{object_in, resolve, root};
use crate::snapshot_activations::{
    A, B, BEAR, ISLAND, committed, granted, pay, power, pump, reject_swapped_permission, select,
    setup,
};
use vizier_magic_wire::MagicCommand;
use vizier_magic_wire::state::ZoneKind::{Battlefield, Hand};

const SOURCE: &str = include_str!("grell_philosopher.jsonl");
const PHILOSOPHER: &str = "d5dc00cb-1510-4ce9-8dd9-0722f65d34b4";
const RAGER: &str = "e409c9be-0c9a-43c3-adb4-8c47afc1d551";
const GOLEM: &str = "f2e1bb32-de4c-4abc-ac15-6e6deaa8fe5f";
const MYR: &str = "6c5cbab6-ee27-46f5-97a7-df85698d1e9f";

#[test]
fn philosopher_grants_each_horror_its_own_payment_permission() {
    let mut cards = vec![
        (PHILOSOPHER, A, Hand),
        (GOLEM, B, Battlefield),
        (MYR, A, Battlefield),
        (RAGER, A, Battlefield),
        (BEAR, A, Battlefield),
    ];
    cards.extend([(ISLAND, A, Battlefield); 5]);
    let (mut game, mut id) = setup(SOURCE, &cards);
    // Phyrexian Rager enters with the puzzle, so its trigger resolves first.
    resolve(&mut game, &mut id);
    let object = object_in(&game, Some(A), Hand, PHILOSOPHER);
    let announced = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    pay(&mut game, &mut id, &announced);
    resolve(&mut game, &mut id);
    select(&mut game, &mut id, GOLEM, MYR);
    reject_swapped_permission(&game, true);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("resolved entry");
        assert!(granted(&copy, PHILOSOPHER).is_some());
        assert!(granted(&copy, RAGER).is_some());
        assert!(granted(&copy, BEAR).is_none());
        let mut next = 1000;
        pump(&mut copy, &mut next, RAGER, 4);
        assert_eq!(power(&copy, PHILOSOPHER), 1);
        assert_eq!(power(&copy, GOLEM), 1);
    }
    pump(&mut game, &mut id, PHILOSOPHER, 3);
    let mut expired = false;
    for _ in 0..80 {
        if game.pending_target_decision().is_some() {
            break;
        }
        if !expired
            && game
                .state()
                .active_flow_context()
                .unwrap()
                .flow()
                .turn
                .normal_turn_player
                == B
        {
            assert!(granted(&game, RAGER).is_none());
            assert!(granted(&game, PHILOSOPHER).is_none());
            assert_eq!(power(&game, PHILOSOPHER), 1);
            expired = true;
        }
        committed(&advance_quietly(&mut game, &mut id));
    }
    assert!(expired);
    select(&mut game, &mut id, GOLEM, MYR);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("resolved upkeep");
        let mut next = 2000;
        pump(&mut copy, &mut next, PHILOSOPHER, 3);
    }
}
