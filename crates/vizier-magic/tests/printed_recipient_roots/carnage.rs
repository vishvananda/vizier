//! Printed random discard and repeat, reached through ordinary game actions.
#[path = "carnage_choices.rs"]
mod choices;
#[path = "carnage_history.rs"]
mod history;

use choices::run_case;

#[test]
fn printed_carnage_mixed_hand_repeats_from_recipient_roots() {
    run_case(history::Hand::Mixed, &[true, false]);
}

#[test]
fn printed_carnage_decline_preserves_other_cards() {
    run_case(history::Hand::Mixed, &[false]);
}

#[test]
fn printed_carnage_repeat_when_no_card_remains() {
    run_case(history::Hand::One, &[true]);
}

#[test]
fn printed_carnage_empty_hand_resolves_without_choice() {
    run_case(history::Hand::Empty, &[]);
}
