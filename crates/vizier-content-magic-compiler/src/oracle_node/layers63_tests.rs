//! Copies of paid objects and grants to sets that are fixed on the
//! battlefield.

use super::tests::audit;

fn accepted(type_line: &str, text: &str) {
    let audits = audit(type_line, text);
    assert!(
        !audits.is_empty()
            && audits
                .iter()
                .all(|ability| ability.lowered.is_some() && ability.refusals.is_empty()),
        "{text}: {audits:?}"
    );
}

#[test]
fn a_permanent_becomes_a_copy_of_the_sacrificed_creature() {
    accepted(
        "Creature — Shapeshifter",
        "{1}, Sacrifice another creature: This creature becomes a copy of the sacrificed creature, except it has this ability.",
    );
}
