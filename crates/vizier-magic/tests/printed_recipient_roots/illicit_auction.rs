use crate::bidding::{A, B, BEAR, answer, committed, forged_raise, life, question, start, waiting};
use crate::knight::{object_in, root};
use vizier_core::PlayerId;
use vizier_magic_wire::{MagicEngine, state::ZoneKind};

const SOURCE: &str = include_str!("illicit_auction.jsonl");
const AUCTION: &str = "dea8c725-455e-4668-877a-df388fe22255";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn controller(game: &MagicEngine) -> PlayerId {
    let creature = object_in(game, None, ZoneKind::Battlefield, BEAR);
    game.current_characteristics(creature)
        .unwrap()
        .controller
        .unwrap()
}

#[test]
fn fixed_zero_stands_or_the_last_raiser_controls_the_target() {
    let mut game = start(SOURCE, AUCTION, MOUNTAIN, 5, Some(B));
    question(&game, B, 1);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        assert_eq!(controller(&copy), B);
        committed(&answer(&mut copy, B, None));
        assert_eq!(controller(&copy), A);
        assert_eq!((life(&copy, A), life(&copy, B)), (20, 20));
    }
    waiting(&answer(&mut game, B, Some(6)));
    question(&game, A, 7);
    waiting(&answer(&mut game, A, Some(8)));
    question(&game, B, 9);
    forged_raise(&game);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        committed(&answer(&mut copy, B, None));
        assert_eq!(controller(&copy), A);
        assert_eq!((life(&copy, A), life(&copy, B)), (12, 20));
    }
    committed(&answer(&mut game, B, None));
    for viewer in [A, B] {
        let copy = root(&game, viewer).expect("settled indefinite control");
        assert_eq!(controller(&copy), A);
        assert_eq!(life(&copy, A), 12);
        assert!(copy.pending_variable_decision().is_none());
    }
}

#[test]
fn opponent_outbids_the_controller_of_the_target() {
    let mut game = start(SOURCE, AUCTION, MOUNTAIN, 5, Some(A));
    waiting(&answer(&mut game, B, Some(2)));
    question(&game, A, 3);
    committed(&answer(&mut game, A, None));
    assert_eq!(controller(&game), B);
    assert_eq!((life(&game, A), life(&game, B)), (20, 18));
}
