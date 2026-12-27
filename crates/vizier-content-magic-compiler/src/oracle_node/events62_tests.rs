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
