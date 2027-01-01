//! CR 118.12, 406.3, 607.2a. Each upkeep excludes only its own arrivals.
use crate::exile_payment::{A, B, FOREST, ISLAND, advance, offer, roots, setup};
use crate::{common, knight};
use vizier_magic_wire::state::{PhaseKind, StepKind, ZoneKind};

const SOURCE: &str = include_str!("moonring_mirror.jsonl");
const MIRROR: &str = "037c49e4-39ca-4d72-8f5c-9adc5687601b";

#[test]
fn whole_hand_and_draw_arrivals_are_distinct_across_upkeeps() {
    let (mut game, mut id) = setup(SOURCE, MIRROR, 2, None);
    offer(&mut game, &mut id, 0, 2);
    advance(
        &mut game,
        &mut id,
        A,
        PhaseKind::Beginning,
        Some(StepKind::Draw),
    );
    assert_eq!(common::region(&game, A, ZoneKind::Hand).len(), 1);
    roots(&game, 2);
    knight::resolve(&mut game, &mut id);
    roots(&game, 3);
    advance(&mut game, &mut id, B, PhaseKind::PrecombatMain, None);
    roots(&game, 3);
    offer(&mut game, &mut id, 3, 1);
    knight::object_in(&game, Some(A), ZoneKind::Hand, FOREST);
    knight::object_in(&game, Some(A), ZoneKind::Hand, ISLAND);
    assert_eq!(common::region(&game, B, ZoneKind::Hand).len(), 2);
}

#[test]
fn empty_hand_still_offers_both_choices() {
    let (mut game, mut id) = setup(SOURCE, MIRROR, 0, None);
    offer(&mut game, &mut id, 0, 0);
}
