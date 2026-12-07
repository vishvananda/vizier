//! Bargain payment and entry outcomes must survive recipient execution.
use crate::player_view_retained_cost_tests::compare_cases;

#[test]
fn legal_bargain_payments_and_exemplars_agree_through_player_view() {
    compare_cases(&[
        ("foundation/02-casting/bargain-artifact", 0),
        ("foundation/02-casting/bargain-enchantment", 0),
        (
            "foundation/02-casting/bargain-controlled-foreign-artifact",
            0,
        ),
        ("foundation/02-casting/bargain-creature-token", 0),
        ("foundation/02-casting/bargain-declined", 0),
        ("foundation/02-casting/bargain-entry-paid", 0),
        ("foundation/02-casting/bargain-entry-declined", 0),
        ("foundation/02-casting/bargain-entry-uncast", 0),
        ("foundation/02-casting/bargain-exile-artifact", 0),
        ("foundation/02-casting/bargain-exile-enchantment", 0),
        ("sets/WOE/ice-out", 0),
        ("sets/WOE/high-fae-negotiator", 0),
        ("sets/WOE/hamlet-glutton", 0),
        ("sets/WOE/troublemaker-ouphe", 0),
    ]);
}

#[test]
fn bargain_refusals_agree_through_player_view() {
    compare_cases(&[
        ("foundation/02-casting/bargain-rejects-nontoken-creature", 1),
        ("foundation/02-casting/bargain-rejects-land", 1),
        (
            "foundation/02-casting/bargain-rejects-opponents-artifact",
            1,
        ),
        ("foundation/02-casting/bargain-rejects-hand-artifact", 1),
        (
            "foundation/02-casting/bargain-declined-insufficient-mana",
            1,
        ),
        (
            "foundation/02-casting/bargain-cannot-remove-colored-cost",
            1,
        ),
        ("foundation/02-casting/bargain-missing-sacrifice", 1),
    ]);
}

#[path = "player_view_bargain_root_tests.rs"]
pub(crate) mod roots;

#[path = "bargain_atomic_payment_tests.rs"]
pub(crate) mod atomic_payment;
