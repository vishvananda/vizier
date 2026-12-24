//! Costs of cards in a hand, of counters and of one of two acts, paid while
//! an ability resolves (CR 118.12).
use crate::gather::Gather as _;
use crate::oracle_node::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

fn accepted(type_line: &str, text: &str) {
    assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
}

#[test]
fn a_payer_discards_the_named_cards() {
    for (type_line, text) in [
        (
            "Creature — Horror",
            "When this creature enters, sacrifice it unless you discard a creature card.",
        ),
        (
            "Creature — Minotaur",
            "When this creature enters, sacrifice it unless you discard a card at random.",
        ),
        (
            "Enchantment",
            "Whenever an opponent casts a spell, that player loses 5 life unless they discard a card.",
        ),
    ] {
        accepted(type_line, text);
    }
}

/// The payer names one of the costs that they can pay, or declines (rule
/// 118.12).
#[test]
fn a_payer_names_one_of_two_costs() {
    for text in [
        "Whenever this creature attacks, you may sacrifice an artifact or discard a card. If you do, draw a card.",
        "Whenever this creature attacks, you may sacrifice two artifacts or discard a card. If you do, draw a card.",
        "Whenever this creature attacks, you may sacrifice an artifact or pay 2 life. If you do, draw a card.",
    ] {
        accepted("Creature — Human Detective", text);
    }
    // Either cost can remove a counter that the payer chooses.
    accepted(
        "Creature — Human Detective",
        "Whenever this creature attacks, you may sacrifice an artifact or remove a counter from a permanent you control. If you do, draw a card.",
    );
}

#[test]
fn a_counter_pays_only_on_the_permanent_that_the_cost_names() {
    accepted(
        "Creature — Golem",
        "At the beginning of your upkeep, sacrifice this creature unless you remove a +1/+1 counter from it.",
    );
    accepted(
        "Artifact",
        "Whenever you cast an instant or sorcery spell, you may put a charge counter on this artifact. If you do, you gain 1 life.",
    );
    // The payer chooses the permanent and the kind of counter.
    accepted(
        "Creature — Golem",
        "At the beginning of your upkeep, sacrifice this creature unless you remove a counter from a permanent you control.",
    );
}
