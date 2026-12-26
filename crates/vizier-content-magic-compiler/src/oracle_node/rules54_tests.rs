//! Untap steps of other players (rule 502.3) and the mana spent on a spell
//! that a trigger observed (rule 601.2h).
use crate::gather::Gather as _;
use crate::oracle_node::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

fn accepted(type_line: &str, text: &str) {
    assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
}

#[test]
fn a_rule_of_an_untap_step_binds_the_named_players() {
    for (type_line, text) in [
        (
            "Plane — Dominaria",
            "All permanents untap during each player's untap step.",
        ),
        (
            "Sorcery",
            "Tap all creatures target player controls. Those creatures don't untap during that \
             player's next untap step.",
        ),
        (
            "Instant",
            "Creatures don't untap during target player's next untap step.",
        ),
    ] {
        accepted(type_line, text);
    }
    // "Each opponent's" is not "each other player's" in a game of teams.
    assert!(
        !refusals(
            "Ongoing Scheme",
            "Untap all permanents you control during each opponent's untap step."
        )
        .is_empty()
    );
}

#[test]
fn a_trigger_reads_one_number_of_the_payment_of_a_spell() {
    for (type_line, text) in [
        (
            "Artifact",
            "Whenever a player casts a spell, if no colored mana was spent to cast it, counter \
             that spell.",
        ),
        (
            "Creature — Avatar",
            "Whenever you cast an instant or sorcery spell, creatures you control get +1/+0 \
             until end of turn for each color of mana spent to cast that spell.",
        ),
    ] {
        accepted(type_line, text);
    }
}

/// The payer chooses the objects of the cost as they pay (rule 118.12).
#[test]
fn a_payer_chooses_among_named_objects() {
    for (type_line, text) in [
        (
            "Legendary Creature — Construct",
            "Trample\nWhenever you attack, you may remove a +1/+1 counter from each of two \
             creatures you control. If you do, draw a card and create a 2/2 colorless Robot \
             artifact creature token.",
        ),
        (
            "Enchantment",
            "Whenever one or more creatures you control deal combat damage to a player, you may \
             sacrifice one of them. If you do, reveal cards from the top of your library until \
             you reveal a creature card that shares a creature type with the sacrificed \
             creature. Put that card onto the battlefield and the rest on the bottom of your \
             library in a random order.",
        ),
    ] {
        accepted(type_line, text);
    }
}

/// Players that only a permanent can name (rule 101.2).
#[test]
fn a_cast_prohibition_names_its_players() {
    accepted(
        "Artifact Creature — Human Rogue",
        "Each player who has cast a nonartifact spell this turn can't cast additional \
         nonartifact spells.",
    );
    accepted(
        "Creature — Dragon",
        "As long as this creature is attacking, defending player can't cast spells.",
    );
    // A limit of another kind of spell than the one counted is no limit of one.
    assert!(
        !refusals(
            "Creature — Human",
            "Each player who has cast a creature spell this turn can't cast additional \
             artifact spells."
        )
        .is_empty()
    );
}

#[test]
fn a_loop_over_objects_offers_each_payer_a_payment() {
    for (type_line, text) in [
        (
            "Sorcery",
            "For each Spirit, return it to its owner's hand unless that player pays {3}.",
        ),
        (
            "Instant",
            "Look at the top five cards of your library. For each card, put that card into your \
             graveyard unless you pay 2 life. Then put the rest into your hand.",
        ),
        (
            "Instant",
            "For each opponent, choose up to one target creature that player controls, then \
             return that creature to its owner's hand unless its controller has you draw a card.",
        ),
    ] {
        accepted(type_line, text);
    }
    // The permanent that is its own payment, and the count of those that stay,
    // are not read.
    assert!(
        !refusals(
            "Sorcery",
            "For each opponent, choose up to one target artifact or enchantment that player \
             controls. For each permanent chosen this way, its controller may exile it. Then if \
             one or more of the chosen permanents are still on the battlefield, you search your \
             library for up to that many land cards, put them onto the battlefield tapped, then \
             shuffle."
        )
        .is_empty()
    );
}

#[test]
fn the_untap_symbol_is_a_payment_beside_a_resolution() {
    accepted(
        "Land",
        "When this land enters, scry 1. If you weren't the starting player, you may untap this \
         land instead.",
    );
}

#[test]
fn a_payment_or_another_fact_gives_one_effect() {
    accepted(
        "Creature — Dinosaur",
        "When this creature enters, you may reveal a Dinosaur card from your hand. If you do or \
         if you control another Dinosaur, you gain 3 life.",
    );
}

#[test]
fn an_attacker_can_bring_other_creatures_into_the_attack() {
    accepted(
        "Creature \u{2014} Lizard",
        "If this creature attacks, all creatures you control attack if able.",
    );
    accepted(
        "Enchantment",
        "If a creature an opponent controls attacks, all creatures that opponent controls attack \
         if able.",
    );
}

#[test]
fn one_effect_binds_a_player_and_the_creatures_of_that_player() {
    accepted(
        "Legendary Creature \u{2014} Human Cleric",
        "Discard another card named Node Probe: Target player can't cast spells this turn, and \
         creatures that player controls can't attack this turn.",
    );
}

#[test]
fn a_cost_returns_a_card_that_is_exiled_with_the_source() {
    for text in [
        "{1}, Put a card exiled with this artifact into its owner's graveyard: Draw a card.",
        "{1}, Put a creature card exiled with this artifact into its owner's graveyard: Draw a card.",
    ] {
        accepted("Artifact", text);
    }
}
