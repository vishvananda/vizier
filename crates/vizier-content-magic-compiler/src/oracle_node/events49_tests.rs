//! Delayed triggers for the end step of a granted extra turn.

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
