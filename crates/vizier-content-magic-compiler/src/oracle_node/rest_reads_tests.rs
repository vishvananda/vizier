//! References, sets, numbers, conditions and filters that had no other owner,
//! on printed wordings.

use super::tests::audit;
use crate::gather::Gather as _;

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

fn names(type_line: &str, text: &str, gap: &str) {
    let found = refusals(type_line, text);
    assert!(
        found.iter().any(|refusal| refusal.contains(gap)),
        "{text}: {found:?}"
    );
}

/// "The rest" leaves out the cards that an earlier instruction placed, and a
/// chosen card can go back on top of its library (CR 401.4 and 608.2c).
#[test]
fn the_rest_of_looked_at_cards_leaves_out_the_placed_ones() {
    lowers(&[
        (
            "Instant",
            "Look at the top three cards of your library. Put one of those cards into your hand, one on top of your library, and one on the bottom of your library.",
        ),
        (
            "Creature — Human Wizard",
            "When this creature enters, look at the top three cards of your library. You may put one of those cards back on top of your library. Put the rest into your graveyard.",
        ),
    ]);
}

/// A player or recipient that the engine does not keep is refused by name.
#[test]
fn an_absent_player_or_recipient_is_named() {
    // "That player or a planeswalker that player controls" is a choice the
    // engine asks; a creature among the recipients is not.
    lowers(&[(
        "Enchantment — Aura Curse",
        "Enchant player\nAt the beginning of enchanted player's upkeep, this Aura deals 1 damage to that player or a planeswalker that player controls.",
    )]);
    names(
        "Enchantment — Aura Curse",
        "Enchant player\nAt the beginning of enchanted player's upkeep, this Aura deals 1 damage to that player or a creature that player controls.",
        "recipient chosen on resolution",
    );
}

/// A card name chosen as the ability resolves is a value of the predicate
/// (rules 201.2 and 608.2d), with any printed restriction of the names.
#[test]
fn a_resolution_chooses_the_card_name_that_a_filter_reads() {
    lowers(&[
        (
            "Instant",
            "Choose a card name, then target player mills a card. If a card with the chosen name was milled this way, you draw two cards. Otherwise, you draw a card.",
        ),
        (
            "Sorcery",
            "Choose a nonland card name. Target player reveals their hand. That player discards a card with that name. If they can't, you draw a card.",
        ),
    ]);
}

/// The faces of a card and the symbols of its printed cost are facts of the
/// card (rules 107.4, 701.27g and 712.1).
#[test]
fn a_filter_reads_the_faces_and_the_cost_symbols_of_a_card() {
    lowers(&[
        (
            "Creature — Mutant",
            "This creature gets +1/+0 for each transformed permanent you control.",
        ),
        (
            "Creature — Human Cleric",
            "Sacrifice this creature: Counter target spell with {X} in its mana cost unless its controller pays {3}.",
        ),
    ]);
}
