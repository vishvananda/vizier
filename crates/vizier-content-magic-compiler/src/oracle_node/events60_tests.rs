//! Owners of triggers, events and history.

use super::tests::audit;

/// Whether every ability of the text compiles.
fn admitted(text: &str) -> bool {
    audit("Creature", text)
        .iter()
        .all(super::AbilityAudit::admitted)
}

#[test]
fn the_first_combat_damage_of_a_turn_is_counted_from_the_history() {
    assert!(admitted(
        "Whenever this creature deals combat damage to a player for the first time each turn, you gain 2 life."
    ));
    // Several creatures can deal at once, so their records are not counted.
    assert!(!admitted(
        "Whenever a creature you control deals combat damage to a player for the first time each turn, you gain 2 life."
    ));
}

#[test]
fn a_permanent_that_becomes_saddled_is_watched() {
    assert!(admitted(
        "Whenever this creature becomes saddled for the first time each turn, you gain 2 life.\nSaddle 2 (Tap any number of other creatures you control with total power 2 or more: This Mount becomes saddled until end of turn. Saddle only as a sorcery.)"
    ));
}
