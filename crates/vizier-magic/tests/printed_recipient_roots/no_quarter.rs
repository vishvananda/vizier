//! TMP — both directions of a strict comparison in the same declaration.

use crate::block_pair::{
    A, B, BEAR, CORPSE, CRAB, PLAINS, SHIFT, battlefield, before_blocks, block, in_graveyard,
    ordered, power, resolve, respond, stack,
};
use crate::knight::root;

const CARDS: &str = include_str!("no-quarter.jsonl");
const WATCH: &str = "d238a5c1-f992-4f89-851a-de75b59f6793";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const GROWTH: &str = "5748ebf1-24e3-499d-ab7c-c2cebd462a24";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

#[test]
fn weaker_members_in_both_directions_and_both_orders() {
    let before = before_blocks(CARDS, (WATCH, B), &[BEAR], &[GIANT, MEMNITE], None);
    for seat in [A, B] {
        let mut pending = root(&before, seat).unwrap();
        block(&mut pending, &[(GIANT, BEAR), (MEMNITE, BEAR)]);
        let first = [false, true].map(|reverse| {
            let placed = ordered(&pending, B, reverse);
            let mut branch = root(&placed, seat).unwrap();
            let mut id = 300;
            resolve(&mut branch, &mut id);
            assert_eq!(stack(&branch), 1);
            let bear_died = in_graveyard(&branch, A, BEAR);
            assert_ne!(bear_died, in_graveyard(&branch, B, MEMNITE));
            let mut last = root(&branch, seat).unwrap();
            resolve(&mut last, &mut id);
            let after = root(&last, seat).unwrap();
            assert_eq!(stack(&after), 0);
            assert!(in_graveyard(&after, A, BEAR));
            assert!(in_graveyard(&after, B, MEMNITE));
            assert_eq!(power(&after, GIANT), 3);
            bear_died
        });
        assert_ne!(first[0], first[1]);
    }
}

#[test]
fn equal_power_and_a_late_power_change() {
    let mut equal = before_blocks(CARDS, (WATCH, A), &[CORPSE], &[BEAR], None);
    block(&mut equal, &[(BEAR, CORPSE)]);
    let mut before = before_blocks(
        CARDS,
        (WATCH, A),
        &[CRAB],
        &[BEAR],
        Some((A, GROWTH, FOREST)),
    );
    block(&mut before, &[(BEAR, CRAB)]);
    assert_eq!(stack(&before), 1);
    for seat in [A, B] {
        assert_eq!(stack(&root(&equal, seat).unwrap()), 0);
        let mut branch = root(&before, seat).unwrap();
        respond(&mut branch, A, GROWTH, CRAB);
        let mut restored = root(&branch, seat).unwrap();
        assert_eq!(power(&restored, CRAB), 4);
        resolve(&mut restored, &mut 300);
        assert!(in_graveyard(&restored, A, CRAB));
        assert_eq!(power(&restored, BEAR), 2);
    }
}

#[test]
fn the_weaker_blocker_left_and_returned() {
    let mut before = before_blocks(
        CARDS,
        (WATCH, B),
        &[BEAR],
        &[CRAB],
        Some((B, SHIFT, PLAINS)),
    );
    block(&mut before, &[(CRAB, BEAR)]);
    assert_eq!(stack(&before), 1);
    for seat in [A, B] {
        let mut game = root(&before, seat).unwrap();
        let old = battlefield(&game, CRAB);
        respond(&mut game, B, SHIFT, CRAB);
        assert_ne!(old, battlefield(&game, CRAB));
        let mut restored = root(&game, seat).unwrap();
        resolve(&mut restored, &mut 300);
        let after = root(&restored, seat).unwrap();
        assert_eq!(power(&after, CRAB), 1);
        assert_eq!(power(&after, BEAR), 2);
        assert_eq!(stack(&after), 0);
    }
}
