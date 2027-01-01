//! Only the card discarded by the opponent's effect returns.
use crate::common::region;
use crate::discard_observation::{A, B, both, discard};
use crate::knight::{object_in, resolve, root};
use vizier_magic_wire::MagicEngine;
use vizier_magic_wire::state::ZoneKind;

const CARD: &str = "9250eb9e-690f-4563-8132-d737f6d22883";

fn returns(game: &mut MagicEngine, id: &mut u64) {
    let before = object_in(game, Some(B), ZoneKind::Graveyard, CARD);
    assert!(region(game, B, ZoneKind::Hand).is_empty());
    resolve(game, id);
    let after = object_in(game, Some(B), ZoneKind::Hand, CARD);
    assert_ne!(before, after);
    assert!(region(game, B, ZoneKind::Graveyard).is_empty());
    assert_eq!(region(game, A, ZoneKind::Graveyard).len(), 1);
}

#[test]
fn opponent_discard_returns_the_captured_card_in_both_roots() {
    let (mut game, mut id) = discard(include_str!("quagnoth.jsonl"), CARD, &[]);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = id;
        returns(&mut copy, &mut next);
    }
    returns(&mut game, &mut id);
    both(&game, "returned to private hand");
}
