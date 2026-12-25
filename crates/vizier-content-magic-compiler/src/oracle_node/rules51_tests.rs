//! Lowering tests for replacement and rules mechanics.

use crate::gather::Gather as _;

use super::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn entry_untapped_rules_lower_and_other_changes_still_refuse() {
    for (type_line, text) in [
        ("Enchantment", "Lands you control enter untapped."),
        ("Land", "Gates you control enter untapped."),
        (
            "Enchantment",
            "Creatures your opponents control enter untapped.",
        ),
        (
            "Creature — Turtle",
            "As long as this creature is tapped, other permanents enter tapped.\n\
             As long as this creature is untapped, other permanents enter untapped.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }

    let copy = refusals(
        "Enchantment",
        "Creatures you control enter as a copy of this creature.",
    );
    assert!(
        copy.iter()
            .any(|row| row.contains("no change to another permanent's entry but tapping")),
        "{copy:?}"
    );
}
