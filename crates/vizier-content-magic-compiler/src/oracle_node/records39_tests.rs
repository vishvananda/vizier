//! The objects of an earlier instruction that states no receipt of its own:
//! the engine records its zone changes as they are performed (rules 400.7,
//! 608.2c and 608.2h).

use super::tests::{audit, probe_source};
use crate::oracle_node::CompilePath;

fn assert_node(type_line: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        audit(type_line, text)
    );
    let card = card.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked)
        .unwrap_or_else(|error| panic!("catalog {text}: {error:?}"));
}

fn assert_refused(type_line: &str, text: &str, gap: &str) {
    let audits = audit(type_line, text);
    assert!(format!("{audits:?}").contains(gap), "{text}: {audits:?}");
}

#[test]
fn a_later_instruction_reads_the_recorded_moves() {
    for text in [
        "Look at the top four cards of your library. Put one of them into your hand and the \
         rest into your graveyard. You gain life equal to the greatest power among creature \
         cards put into your graveyard this way.",
        "Return all creatures to their owners' hands. For each opponent who controlled a \
         creature returned this way, you create two 1/1 blue Faerie creature tokens with \
         flying and \"This token can block only creatures with flying.\"",
        "Return all nonland permanents to their owners' hands. If you return four or more \
         nontoken permanents you control this way, you may put a permanent card from your \
         hand onto the battlefield.",
        "Exile target creature or planeswalker. Search its controller's graveyard, hand, and \
         library for any number of cards with the same name as that permanent and exile them. \
         That player shuffles, then draws a card for each card exiled from their hand this way.",
    ] {
        assert_node("Sorcery", text);
    }
}

/// A shuffle takes the cards of the move into its own instruction, which
/// records no move of them.
#[test]
fn a_move_that_another_instruction_performs_stays_refused() {
    assert_refused(
        "Sorcery",
        "Shuffle all cards from your graveyard into your library. Target player mills that \
         many cards.",
        "record of the objects that this instruction changed",
    );
}

/// The exiled card has returned, and the zone test of the text asks for
/// where it was.
#[test]
fn a_zone_test_of_a_departed_card_stays_refused() {
    assert_refused(
        "Sorcery",
        "Exile target creature you control, then return that card to the battlefield under \
         its owner's control. If a Pirate was exiled this way, draw a card.",
        "zone condition in a predicate of this reader",
    );
}

#[test]
fn those_objects_are_what_an_earlier_instruction_recorded() {
    assert_node(
        "Enchantment",
        "When this enchantment enters, tap X target creatures. Put a stun counter on each of \
         those creatures you don't control.",
    );
    assert_node(
        "Enchantment",
        "When this enchantment enters, target player exiles all cards from their hand face \
         down, then draws that many cards.",
    );
}

/// The text looks in one graveyard for the destroyed cards, which the
/// instruction does not keep.
#[test]
fn an_action_on_destroyed_objects_in_an_unnamed_zone_stays_refused() {
    assert_refused(
        "Sorcery",
        "Destroy all enchantments.\nThreshold — If there are seven or more cards in your \
         graveyard, instead destroy all enchantments, then return all cards in your graveyard \
         destroyed this way to the battlefield.",
        "zone condition in a predicate of this reader",
    );
}

#[test]
fn a_set_is_read_after_a_reveal_or_a_choice() {
    assert_node(
        "Creature — Sphinx",
        "Flying\nWhenever this creature deals damage to an opponent, you may reveal your hand. If \
         cards with at least six different mana values are revealed this way, that player loses \
         the game.",
    );
}

#[test]
fn the_exile_record_is_read_after_the_instruction_before() {
    assert_node(
        "Artifact",
        "{2}, {T}: Exile the top card of your library face down.\n{0}: Sacrifice this artifact. \
         If you do, discard your hand, then put all cards exiled with this artifact into their \
         owner's hand.",
    );
    assert_node(
        "Enchantment",
        "Whenever you cast your first instant or sorcery spell each turn, exile an instant or \
         sorcery card at random from your graveyard. Then copy each card exiled with this \
         enchantment. You may cast any number of the copies without paying their mana costs.",
    );
}

#[test]
fn a_condition_tests_the_object_that_a_move_made() {
    assert_node(
        "Creature — Wizard",
        "{T}: Search your library for a card, put it into your graveyard, then shuffle. If it's \
         an instant or sorcery card, put a +1/+1 counter on this creature.",
    );
}

#[test]
fn a_loop_visits_departed_objects_for_their_players() {
    assert_node(
        "Sorcery",
        "For each player, destroy up to one target creature that player controls. For each \
         creature destroyed this way, its controller creates a 3/3 green Mutant creature token \
         with deathtouch.",
    );
}

#[test]
fn a_count_reads_arrivals_that_no_action_could_find() {
    assert_node(
        "Creature — Human Citizen",
        "When this creature enters, mill four cards. You may put a land card from among them \
         into your hand. If you put a Town card into your hand this way, you gain 2 life.",
    );
    assert_node(
        "Sorcery",
        "Reveal the top five cards of your library and separate them into two piles. An \
         opponent chooses one of those piles. Put that pile into your hand and the other into \
         your graveyard. Create a 0/0 colorless Thopter artifact creature token with flying, \
         then put a +1/+1 counter on it for each card put into your graveyard this way.",
    );
}
