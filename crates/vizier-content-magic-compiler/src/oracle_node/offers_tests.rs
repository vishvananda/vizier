//! Offers that a resolution makes, on printed wordings.
use crate::gather::Gather as _;
use crate::oracle_node::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

fn lowers(cases: &[(&str, &str)]) {
    for (type_line, text) in cases {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

fn refuses(cases: &[(&str, &str)]) {
    for (type_line, text) in cases {
        assert_ne!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

/// The limit counts the action, and a trigger that offers it reads the limit
/// (CR 603.2h).
#[test]
fn an_action_that_is_done_once_each_turn_lowers() {
    lowers(&[
        (
            "Creature — Human Cleric",
            "Whenever another creature you control enters, you may draw a card. Do this only once each turn.",
        ),
        (
            "Creature — Human Cleric",
            "Whenever another creature you control enters, you may put a +1/+1 counter on this creature. Do this only once each turn.",
        ),
    ]);
}

#[test]
fn a_once_each_turn_action_without_one_reading_stays_refused() {
    refuses(&[
        // Only the cast procedure knows whether a cast is possible.
        (
            "Creature — Human Wizard",
            "Whenever another creature you control enters, you may cast an instant spell from your hand without paying its mana cost. Do this only once each turn.",
        ),
        (
            "Creature — Human Wizard",
            "Whenever another creature you control enters, you may exchange control of target artifact and target creature. Do this only once each turn.",
        ),
    ]);
}

#[test]
fn an_offered_destruction_of_one_target_lowers() {
    lowers(&[
        (
            "Creature — Human Wizard",
            "Whenever another creature you control enters, you may destroy target artifact. Do this only once each turn.",
        ),
        (
            "Creature — Construct",
            "When this creature enters, you may destroy another target creature. If you do, you gain 2 life.",
        ),
    ]);
}

#[test]
fn an_offered_action_that_is_always_possible_lowers() {
    lowers(&[(
        "Enchantment",
        "At the beginning of your upkeep, you may search your library for a basic land card, reveal that card, put it into your hand, then shuffle. If you do, you gain 2 life.",
    )]);
}

#[test]
fn an_offered_action_with_a_test_lowers() {
    lowers(&[
        (
            "Sorcery",
            "You may put target creature card from your graveyard on top of your library. If you do, you gain 3 life and target creature gets -2/-2 until end of turn.",
        ),
        (
            "Creature — Goblin Warlock",
            "Whenever this creature attacks, you may blight 1. If you do, draw a card.",
        ),
    ]);
}

/// The choice from a revealed hand is a part of the offer, and its filter
/// names the owner of the hand (CR 108.3, 608.2d).
#[test]
fn an_offered_choice_from_a_seen_hand_lowers() {
    lowers(&[(
        "Sorcery",
        "Target opponent reveals their hand. You may choose a nonland card from it. If you do, that player discards that card. If you don't, that player discards two cards.",
    )]);
}

#[test]
fn an_offered_action_without_a_test_stays_refused() {
    refuses(&[(
        "Creature — Illusion",
        "Whenever an opponent casts a spell, you may exchange control of this creature and that spell. If you do, draw a card.",
    )]);
}

/// A charge to attack the source's controller or their planeswalkers is paid
/// by the declaring player (CR 508.1h).
#[test]
fn a_charge_to_attack_you_lowers() {
    lowers(&[
        (
            "Enchantment",
            "Creatures can't attack you unless their controller pays {2} for each creature they control that's attacking you.",
        ),
        (
            "Enchantment",
            "Creatures can't attack you or planeswalkers you control unless their controller pays {1} for each of those creatures.",
        ),
        // The generic amount is read as the costs are determined (CR 508.1h).
        (
            "Enchantment",
            "Creatures can't attack you or planeswalkers you control unless their controller pays {X} for each of those creatures, where X is the number of enchantments you control.",
        ),
    ]);
}

#[test]
fn a_charge_to_attack_that_is_not_fixed_generic_mana_stays_refused() {
    refuses(&[
        (
            "Enchantment",
            "Creatures can't attack you or planeswalkers you control unless their controller pays 2 life for each of those creatures.",
        ),
        (
            "Enchantment",
            "Creatures can't attack you or planeswalkers you control unless their controller pays {G} for each of those creatures.",
        ),
    ]);
}
