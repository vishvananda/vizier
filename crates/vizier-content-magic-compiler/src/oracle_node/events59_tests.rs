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

#[test]
fn a_permanent_of_the_event_explores_or_connives_also_once_it_left() {
    assert!(admitted(
        "Whenever a creature you control enters, it explores. (Reveal the top card of your library. Put that card into your hand if it's a land. Otherwise, put a +1/+1 counter on the creature, then put the card back or put it into your graveyard.)"
    ));
    assert!(admitted(
        "Whenever an equipped creature you control attacks, it connives. (Draw a card, then discard a card. If you discarded a nonland card, put a +1/+1 counter on that creature.)"
    ));
}

#[test]
fn a_death_of_the_host_or_another_creature_gives_its_power() {
    assert!(admitted(
        "Whenever enchanted creature or another creature you control dies, draw cards equal to that creature's power."
    ));
}

#[test]
fn a_permanent_that_left_gives_its_counters_to_a_target() {
    assert!(admitted(
        "Whenever a permanent you control leaves the battlefield, if it had counters on it, put those counters on target permanent you control."
    ));
}
