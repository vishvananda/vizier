//! One coin for each player of a loop, and one instruction for each side.
use super::whole_visits_tests::{all, applies, compile, loops, refused};
use vizier_rules::{ActionKind, GATHERED_PLAYERS_CAPTURE, Operation, ValueType};

/// The gathered sets of players that the block adds to.
fn gathers(operations: &[Operation]) -> usize {
    let mut tags: Vec<u16> = all(operations)
        .into_iter()
        .filter_map(|operation| {
            if let Operation::Capture { capture_tag, value } = operation
                && value.value_type == ValueType::Player
            {
                Some(*capture_tag)
            } else {
                None
            }
        })
        .collect();
    tags.sort_unstable();
    tags.dedup();
    tags.len()
}

/// All players flip before the first one sacrifices (rule 608.2e).
#[test]
fn every_coin_is_flipped_before_a_side_acts() {
    let program = compile(
        "Sorcery",
        "Each player flips a coin. Each player whose coin comes up tails sacrifices a creature \
         of their choice.",
    )
    .unwrap();
    let loops = loops(&program);
    let (flips, later) = loops.split_first().expect("a loop of flips");
    assert_eq!(applies(flips.1, ActionKind::FlipCoins), 1);
    assert_eq!(applies(&program.operations, ActionKind::FlipCalledCoins), 0);
    assert_eq!(gathers(flips.1), 2, "the players of each side");
    assert!(
        later
            .iter()
            .all(|(_, body)| applies(body, ActionKind::FlipCoins) == 0)
    );
    assert!(!later.is_empty());
    assert!(
        program
            .captures
            .iter()
            .any(|capture| capture.tag == GATHERED_PLAYERS_CAPTURE)
    );
}

/// The controller calls and flips for each opponent, and then each side is one
/// instruction.
#[test]
fn the_controller_calls_a_coin_for_each_opponent() {
    let program = compile(
        "Sorcery",
        "Flip a coin for each opponent you have. For each flip you win, draw a card. For each \
         flip you lose, this spell deals 3 damage to that player.",
    )
    .unwrap();
    let loops = loops(&program);
    let (flips, later) = loops.split_first().expect("a loop of flips");
    assert_eq!(applies(flips.1, ActionKind::FlipCalledCoins), 1);
    assert_eq!(gathers(flips.1), 2, "the players of each side");
    assert!(
        later
            .iter()
            .all(|(_, body)| applies(body, ActionKind::FlipCalledCoins) == 0)
    );
}

#[test]
fn a_side_that_no_loop_flipped_stays_refused() {
    refused(
        "Sorcery",
        "Each player whose coin comes up tails sacrifices a creature of their choice.",
        "no flip receipt in this program",
    );
    // Each visit would be a separate gain of life for the controller.
    refused(
        "Sorcery",
        "Flip a coin for each opponent you have. For each flip you win, you gain 2 life. For \
         each flip you lose, this spell deals 3 damage to that player.",
        "effect of one visit on another player",
    );
}
