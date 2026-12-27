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

#[test]
fn a_counted_reduction_can_be_of_the_first_spell_of_a_turn() {
    assert!(admitted(
        "The first spell you cast with {X} in its mana cost each turn costs {1} less to cast for each +1/+1 counter on this creature."
    ));
}

#[test]
fn a_cast_prohibition_can_name_spells_with_x() {
    assert!(admitted(
        "Noncreature spells with {X} in their mana costs can't be cast."
    ));
}

#[test]
fn a_cast_trigger_can_compare_the_name_with_the_exiled_cards() {
    assert!(admitted(
        "Whenever an opponent casts a Vampire spell with the same name as a card exiled with this creature, you gain 2 life."
    ));
}

#[test]
fn a_card_can_see_its_own_arrival_in_your_graveyard_from_anywhere() {
    assert!(admitted(
        "When this card is put into your graveyard from anywhere, draw a card."
    ));
}
