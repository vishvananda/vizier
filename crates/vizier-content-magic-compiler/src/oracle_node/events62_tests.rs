//! Owners of triggers, events and history.

use super::tests::audit;

/// Whether every ability of the text compiles.
fn admitted(kind: &str, text: &str) -> bool {
    audit(kind, text).iter().all(super::AbilityAudit::admitted)
}

#[test]
fn an_activation_observer_reads_an_intervening_condition() {
    assert!(admitted(
        "Creature",
        "Whenever you tap an Island for mana, if there are three or more tide counters on this creature, add an additional {U}."
    ));
    assert!(admitted(
        "Enchantment",
        "Whenever a player taps a land for mana, if it's not that player's turn, destroy that land."
    ));
}

#[test]
fn a_damage_trigger_reads_the_excess_damage_of_the_creature() {
    assert!(admitted(
        "Creature",
        "Whenever this creature deals combat damage to a creature, if that creature was dealt excess damage this turn, you get X {E}, where X is that excess damage."
    ));
    assert!(admitted(
        "Creature",
        "Whenever this creature deals damage to a creature, if that creature was dealt excess damage this turn, that creature's controller sacrifices a noncreature, nonland permanent."
    ));
}

#[test]
fn a_death_trigger_pays_with_the_card_and_copies_the_creature() {
    assert!(admitted(
        "Creature",
        "Whenever another nontoken creature you control dies, you may exile it. If you do, create a token that's a copy of that creature, except it's 1/1 and it's a Nightmare in addition to its other types."
    ));
    assert!(admitted(
        "Creature",
        "Whenever another nontoken creature you control dies, you may pay 2 life and exile it. If you do, create a token that's a copy of that creature, except it's 1/1 and has toxic 1."
    ));
}

#[test]
fn a_first_act_of_a_turn_counts_the_player_who_acts() {
    assert!(admitted(
        "Creature",
        "Whenever an opponent loses life for the first time during each of their turns, put a +1/+1 counter on this creature and draw a card."
    ));
    assert!(admitted(
        "Creature",
        "Whenever you gain life for the first time during each of your turns, create a 1/1 white Cat creature token."
    ));
}

#[test]
fn an_emblem_step_trigger_sacrifices_a_permanent() {
    assert!(admitted(
        "Legendary Planeswalker",
        "−6: You get an emblem with \"At the beginning of each opponent's upkeep, that player sacrifices a creature of their choice.\""
    ));
}

#[test]
fn a_card_in_a_graveyard_watches_your_sacrifice() {
    assert!(admitted(
        "Creature — Zombie",
        "When you sacrifice a Clue, return this card from your graveyard to your hand."
    ));
}
