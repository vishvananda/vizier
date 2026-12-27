//! Created triggers of a declaration of attackers.

use crate::gather::Gather as _;

use super::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn a_created_attack_trigger_reads_its_attackers_or_fires_once() {
    for (type_line, text) in [
        (
            "Legendary Planeswalker — Basri",
            "\u{2212}2: Whenever one or more nontoken creatures attack this turn, create that many \
             1/1 white Soldier creature tokens that are tapped and attacking.",
        ),
        (
            "Legendary Planeswalker — Garruk",
            "\u{2212}4: Until your next turn, whenever one or more creatures attack one of your \
             opponents, those creatures get +2/+2 and gain trample until end of turn.",
        ),
        (
            "Sorcery",
            "When you next attack this turn, untap each creature you control.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
    // A body that creates a delayed trigger of its own has no registration.
    let nested = refusals(
        "Land",
        "{2}{W}, {T}: Whenever you attack this turn, create two 1/1 red Warrior creature tokens \
         that are tapped and attacking. Sacrifice them at the beginning of the next end step.",
    );
    assert!(
        nested
            .iter()
            .any(|refusal| refusal.contains("created trigger body ability")),
        "{nested:?}"
    );
}
