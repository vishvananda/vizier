//! Owners of triggers, events and history.

use super::tests::audit;

/// Whether every ability of the text compiles.
fn admitted(text: &str) -> bool {
    audit("Creature", text)
        .iter()
        .all(super::AbilityAudit::admitted)
}

#[test]
fn an_ability_alone_can_be_the_cause_of_a_target() {
    // An ability of one player, with a permanent or a player as the target.
    assert!(admitted(
        "Whenever a player or permanent becomes the target of an ability you control, draw a card. This ability triggers only once each turn."
    ));
    // An ability of a permanent that the text describes by its name.
    assert!(admitted(
        "Whenever another creature becomes the target of an ability of a land you control named Labyrinth of Skophos, you may have this creature fight that creature. (Each deals damage equal to its power to the other.)"
    ));
    // No observer knows which abilities are backup abilities.
    assert!(!admitted(
        "Whenever a creature you control becomes the target of a backup ability, copy that ability. You may choose new targets for the copy. This ability triggers only once each turn."
    ));
}
