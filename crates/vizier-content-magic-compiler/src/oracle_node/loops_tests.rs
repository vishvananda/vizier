//! Decisions, batches and branches at any place in a program.

use super::NodeCapability;
use super::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<NodeCapability> {
    audit(type_line, text)
        .into_iter()
        .flat_map(|ability| ability.refusals)
        .map(|refusal| refusal.capability)
        .collect()
}

/// Only one branch of a payment runs (rule 608.2c), so each copy of the
/// branch starts with the card where the event put it.
#[test]
fn each_branch_of_a_payment_reads_the_event_card() {
    for text in [
        "Whenever a creature an opponent controls dies, you may pay 3 life. If you don't, return that card under your control with a finality counter on it.",
        "Whenever a permanent an opponent controls is put into a graveyard, put that card onto the battlefield under your control unless that opponent pays 3 life.",
    ] {
        let found = refusals("Enchantment", text);
        assert!(found.is_empty(), "{text}: {found:?}");
    }
}

/// The payer of this card is the player who controlled the dead creature,
/// whom the program names by role beside the card.
#[test]
fn a_payment_by_the_event_player_reads_the_event_card() {
    let text = "Whenever a creature an opponent controls dies, they may pay 3 life. If they don't, return that card under your control with a finality counter on it.";
    let found = refusals("Enchantment", text);
    assert!(found.is_empty(), "{found:?}");
}

/// A later instruction of the same branch still follows the move, which the
/// engine has not committed.
#[test]
fn an_instruction_after_the_move_in_one_branch_is_refused() {
    let text = "Whenever a nontoken creature is put into your graveyard from the battlefield, you may pay {4}. If you do, put that card on the bottom of its owner's library and draw a card.";
    let found = refusals("Artifact — Equipment", text);
    assert!(
        found.contains(&NodeCapability::Engine(
            "instruction after an uncommitted move"
        )),
        "{found:?}"
    );
}

/// The record of a pause holds a die result, so a later effect of a results
/// table does not stop a decision in one of its rows (rule 706.2).
#[test]
fn a_die_result_does_not_stop_a_later_decision() {
    let text = "Roll a d20.\n1—9 | Draw two cards.\n10—19 | Scry 2, then draw two cards.\n20 | Scry 3, then draw three cards.";
    let found = refusals("Instant", text);
    assert!(found.is_empty(), "{found:?}");
}

/// Rules 608.2c and 608.2h. The search waits after the discard and reads the
/// discarded card, so the record of the pause holds the capture.
#[test]
fn a_search_after_a_completed_discard_keeps_its_capture() {
    let text = "Inspired — Whenever this creature becomes untapped, you may discard a nonland card. If you do, search your library for a card with the same mana value as that card, reveal it, put it into your hand, then shuffle.";
    let found = refusals("Creature — Human Wizard", text);
    assert!(found.is_empty(), "{found:?}");
}

/// The paid body runs through the instruction evaluator, which commits the
/// batch of several players at its own instruction (rule 608.2c).
#[test]
fn a_batch_of_several_players_follows_a_token_after_a_payment() {
    let text = "Flying\nWhenever this creature deals combat damage to a player, you may pay {2}. If you do, create a 2/2 black Zombie creature token and each opponent mills two cards.";
    let found = refusals("Creature — Dragon", text);
    assert!(found.is_empty(), "{found:?}");
}
