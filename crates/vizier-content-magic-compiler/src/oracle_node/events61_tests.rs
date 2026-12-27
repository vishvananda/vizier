//! Owners of triggers, events and history.

use super::tests::audit;

/// Whether every ability of the text compiles.
fn admitted(kind: &str, text: &str) -> bool {
    audit(kind, text).iter().all(super::AbilityAudit::admitted)
}

#[test]
fn an_entry_record_keeps_that_it_was_face_down() {
    assert!(admitted(
        "Creature",
        "At the beginning of your end step, if a face-down creature entered the battlefield under your control this turn, put a +1/+1 counter on this creature."
    ));
    // The record of an entry does not keep whether it was tapped.
    assert!(!admitted(
        "Creature",
        "At the beginning of your end step, if a tapped creature entered the battlefield under your control this turn, put a +1/+1 counter on this creature."
    ));
}

#[test]
fn a_void_history_is_a_condition_of_a_cost() {
    assert!(admitted(
        "Sorcery",
        "Void — This spell costs {2} less to cast if a nonland permanent left the battlefield this turn or a spell was warped this turn.\nDraw a card."
    ));
}

#[test]
fn a_state_of_the_controller_keeps_every_member_of_a_group() {
    assert!(admitted(
        "Creature",
        "Whenever one or more creatures deal combat damage to you while you're the monarch, tap those creatures and put a stun counter on each of them."
    ));
}
