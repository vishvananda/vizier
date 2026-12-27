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
fn a_departure_of_the_source_while_it_has_a_power_is_an_intervening_if() {
    assert!(admitted(
        "When this creature dies or is put into exile while its power is 4 or greater, destroy up to one target nonland permanent."
    ));
    assert!(admitted(
        "When this creature dies or is put into exile while its toughness is 4 or greater, you gain 3 life."
    ));
}

#[test]
fn a_permanent_that_becomes_saddled_is_watched() {
    assert!(admitted(
        "Whenever this creature becomes saddled for the first time each turn, you gain 2 life.\nSaddle 2 (Tap any number of other creatures you control with total power 2 or more: This Mount becomes saddled until end of turn. Saddle only as a sorcery.)"
    ));
}

#[test]
fn a_permanent_turned_face_up_takes_a_use_limit() {
    assert!(admitted(
        "Whenever this creature or another permanent you control is turned face up, scry 1, then draw a card. This ability triggers only once each turn."
    ));
}

#[test]
fn a_declaration_of_all_your_creatures_lowers() {
    assert!(admitted(
        "Whenever all creatures you control attack, draw a card."
    ));
}

#[test]
fn a_hit_of_a_subtype_names_its_dealer_beside_a_token() {
    assert!(admitted(
        "Whenever a Knight you control deals combat damage to a player, put a +1/+1 counter on that creature and create a Blood token."
    ));
}

#[test]
fn a_condition_of_the_event_at_the_beginning_of_a_step_lowers() {
    assert!(admitted(
        "At the beginning of your upkeep, this creature deals 2 damage to each opponent. This ability triggers only if this creature is on the battlefield or if this creature is in your graveyard and you control a Giant."
    ));
}
