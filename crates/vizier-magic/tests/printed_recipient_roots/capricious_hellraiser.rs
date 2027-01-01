//! The entry choice names only the new exile arrivals, including a short draw.
use crate::common::region;
use crate::exile_copy_offer::{
    A, B, BOLT, MOUNTAIN, bolt, choose_original, committed, count, fixture, life, offer, roots,
};
use crate::knight::{object_in, resolve, root};
use vizier_magic_wire::state::ZoneKind;

const CARD: &str = "eb7b024c-da9b-4544-8648-0ac0395cf7fc";
const SOURCE: &str = include_str!("capricious_hellraiser.jsonl");
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const EQUIPMENT: &str = "452e3f5f-ce17-4682-966b-5cc100210aee";

#[test]
fn printed_discount_random_exile_and_free_targeted_copy() {
    let (mut game, mut id) = fixture(SOURCE, CARD, 3, &[BOLT; 9]);
    resolve(&mut game, &mut id);
    roots(&game);
    let mut game = root(&game, B).expect("observer entry root");
    id = 500;
    choose_original(&mut game, &mut id, 3);
    assert_eq!(region(&game, A, ZoneKind::Graveyard).len(), 6);
    assert_eq!(count(&game, ZoneKind::Exile), 5);
    bolt(&mut game, &mut id, 1, B);
    assert_eq!(count(&game, ZoneKind::Exile), 4);
    roots(&game);
    resolve(&mut game, &mut id);
    assert_eq!(life(&game, B), 17);
    assert_eq!(region(&game, A, ZoneKind::Graveyard).len(), 6);
    roots(&game);
}

#[test]
fn printed_permanent_copy_or_decline_leaves_the_original_in_exile() {
    let (mut game, mut id) = fixture(SOURCE, CARD, 6, &[EQUIPMENT, MOUNTAIN, BEAR]);
    resolve(&mut game, &mut id);
    choose_original(&mut game, &mut id, 1);
    let mut declined = game.clone();
    let mut alternate = id;
    committed(&offer(&mut declined, &mut alternate, 1, false));
    assert_eq!(count(&declined, ZoneKind::Exile), 4);
    assert_eq!(count(&declined, ZoneKind::Stack), 0);
    roots(&declined);
    committed(&offer(&mut game, &mut id, 1, true));
    roots(&game);
    resolve(&mut game, &mut id);
    assert_ne!(
        object_in(&game, None, ZoneKind::Battlefield, EQUIPMENT),
        object_in(&game, None, ZoneKind::Exile, EQUIPMENT)
    );
    assert_eq!(count(&game, ZoneKind::Exile), 4);
    roots(&game);
}
