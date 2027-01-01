//! MMQ — each blocker gets one bonus even if the attacker is both colors.

use crate::block_pair::{
    A, B, BEAR, CORPSE, CRAB, PLAINS, SHIFT, battlefield, before_blocks, block, ordered, power,
    resolve, respond, stack,
};
use crate::knight::root;

const CARDS: &str = include_str!("righteous-indignation.jsonl");
const WATCH: &str = "97409c60-537e-4eeb-9d63-be0fde7e8284";
const RAKDOS: &str = "e900b2b5-4bb2-482d-89ee-b5bbaf246698";
const PIKER: &str = "50608184-90d3-43d2-a221-deb186c78323";
const PURELACE: &str = "3773001a-8868-49ec-a406-298cf72359c2";

#[test]
fn one_per_pair_and_both_orders() {
    let before = before_blocks(CARDS, (WATCH, A), &[RAKDOS], &[BEAR, CRAB], None);
    for seat in [A, B] {
        let mut pending = root(&before, seat).unwrap();
        block(&mut pending, &[(BEAR, RAKDOS), (CRAB, RAKDOS)]);
        let first = [false, true].map(|reverse| {
            let placed = ordered(&pending, A, reverse);
            let mut branch = root(&placed, seat).unwrap();
            let mut id = 300;
            resolve(&mut branch, &mut id);
            let powers = (power(&branch, BEAR), power(&branch, CRAB));
            assert!(matches!(powers, (3, 1) | (2, 2)));
            assert_eq!(stack(&branch), 1);
            let mut last = root(&branch, seat).unwrap();
            resolve(&mut last, &mut id);
            assert_eq!(stack(&last), 0);
            let after = root(&last, seat).unwrap();
            assert_eq!((power(&after, BEAR), power(&after, CRAB)), (3, 2));
            assert_eq!(power(&after, RAKDOS), 2);
            powers
        });
        assert_ne!(first[0], first[1]);
    }
}

#[test]
fn color_is_checked_on_the_attacker_at_the_block() {
    let mut wrong = before_blocks(CARDS, (WATCH, B), &[BEAR], &[PIKER], None);
    block(&mut wrong, &[(PIKER, BEAR)]);
    let mut before = before_blocks(
        CARDS,
        (WATCH, B),
        &[CORPSE],
        &[CRAB],
        Some((A, PURELACE, PLAINS)),
    );
    block(&mut before, &[(CRAB, CORPSE)]);
    assert_eq!(stack(&before), 1);
    for seat in [A, B] {
        assert_eq!(stack(&root(&wrong, seat).unwrap()), 0);
        let mut branch = root(&before, seat).unwrap();
        respond(&mut branch, A, PURELACE, CORPSE);
        let mut after = root(&branch, seat).unwrap();
        resolve(&mut after, &mut 300);
        assert_eq!(power(&after, CRAB), 2);
        assert_eq!(power(&after, CORPSE), 2);
        assert_eq!(stack(&after), 0);
    }
}

#[test]
fn returned_blocker_does_not_inherit_the_bonus() {
    let mut before = before_blocks(
        CARDS,
        (WATCH, A),
        &[PIKER],
        &[BEAR],
        Some((B, SHIFT, PLAINS)),
    );
    block(&mut before, &[(BEAR, PIKER)]);
    assert_eq!(stack(&before), 1);
    for seat in [A, B] {
        let mut game = root(&before, seat).unwrap();
        let old = battlefield(&game, BEAR);
        respond(&mut game, B, SHIFT, BEAR);
        assert_ne!(old, battlefield(&game, BEAR));
        let mut restored = root(&game, seat).unwrap();
        resolve(&mut restored, &mut 300);
        let after = root(&restored, seat).unwrap();
        assert_eq!(power(&after, BEAR), 2);
        assert_eq!(stack(&after), 0);
    }
}
