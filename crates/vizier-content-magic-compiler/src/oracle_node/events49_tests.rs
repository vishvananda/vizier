//! Delayed triggers for the end step of a granted extra turn, and the
//! conditions of a granted permission to play cards.

use crate::gather::Gather as _;

use super::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn the_end_step_of_a_granted_turn_is_scheduled() {
    assert_eq!(
        refusals(
            "Sorcery",
            "Take an extra turn after this one. At the beginning of that turn's end step, you \
             lose the game.",
        ),
        Vec::<String>::new()
    );
    // The creator's continuous effect locks objects that the loss never reads.
    assert_eq!(
        refusals(
            "Sorcery",
            "Creatures you control gain indestructible. Take an extra turn after this one. At the \
             beginning of that turn's end step, you lose the game.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_granted_permission_takes_a_condition_that_is_asked_at_each_use() {
    let accepted = |condition: &str| {
        refusals(
            "Creature — Kavu",
            &format!("When this creature enters, exile the top card of your library. {condition}"),
        )
    };
    assert_eq!(
        accepted("During any turn you attacked with a Rogue, you may play that card."),
        Vec::<String>::new()
    );
    assert_eq!(
        accepted("For as long as that card remains exiled, you may play it if you control a Kavu."),
        Vec::<String>::new()
    );
    assert_eq!(
        accepted("During any turn you attacked with this creature, you may play that card."),
        Vec::<String>::new()
    );
    // A recorded attack does not keep whether the attacker was a commander.
    let commander =
        accepted("During any turn you attacked with a commander, you may play that card.");
    assert!(
        commander
            .iter()
            .any(|refusal| refusal.contains("condition of a permission")),
        "{commander:?}"
    );
}
