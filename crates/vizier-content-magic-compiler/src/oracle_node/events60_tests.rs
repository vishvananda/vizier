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
