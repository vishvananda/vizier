//! Owners of triggers, events and history.

use super::tests::audit;

/// Whether every ability of the text compiles.
fn admitted(text: &str) -> bool {
    audit("Creature", text)
        .iter()
        .all(super::AbilityAudit::admitted)
}

#[test]
fn a_death_and_an_arrival_from_a_hand_or_library_are_one_ability() {
    assert!(admitted(
        "When this creature dies or is put into your graveyard from your hand or library, conjure a card named Node Probe into your graveyard."
    ));
}
