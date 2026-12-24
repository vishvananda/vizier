//! Offers to move a named object, or to choose and move one, on printed
//! wordings.
use crate::gather::Gather as _;
use crate::oracle_node::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn a_payer_moves_the_card_that_the_cost_names() {
    for (type_line, text) in [
        (
            "Creature — Human Wizard",
            "When this creature dies, you may exile it. If you do, draw a card.",
        ),
        (
            "Creature — Spirit",
            "At the beginning of your upkeep, you may exile this creature. If you do, you gain 2 life.",
        ),
        (
            "Artifact",
            "When there are four or more page counters on this artifact, exile it. If you do, you gain 4 life.",
        ),
        (
            "Creature — Elf Ranger",
            "When this creature enters, return up to one other target permanent you control to its owner's hand. If you do, put a +1/+1 counter on this creature.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

/// The offer to move every card of a set asks for no choice of cards. "If
/// you do" asks whether the player chose to (rule 118.12).
#[test]
fn an_offer_to_move_every_described_card_lowers() {
    let text = "At the beginning of your upkeep, you may exile all creature cards from your graveyard. If you do, draw a card.";
    assert_eq!(
        refusals("Creature — Zombie", text),
        Vec::<String>::new(),
        "{text}"
    );
}

/// The offer reads the size of the hand, and the choice of the card is the
/// ordinary choice node.
#[test]
fn a_choice_from_a_hand_inside_the_offer_lowers() {
    let text = "Node Probe deals 3 damage to target creature. You may put a card from your hand on the bottom of your library. If you do, draw a card.";
    assert_eq!(refusals("Instant", text), Vec::<String>::new());
}

#[test]
fn a_move_without_one_reading_stays_refused() {
    // Two targets can be moved in part.
    let text = "When this creature enters, return up to two other target permanents you control to their owners' hands. If you do, draw a card.";
    assert_ne!(
        refusals("Creature — Elf Ranger", text),
        Vec::<String>::new(),
        "{text}"
    );
    // The trigger keeps the card that died beside the target.
    let text = "When this creature dies, you may exile it. If you do, return target creature card from your graveyard to your hand.";
    assert_eq!(
        refusals("Creature — Elemental", text),
        Vec::<String>::new(),
        "{text}"
    );
}
