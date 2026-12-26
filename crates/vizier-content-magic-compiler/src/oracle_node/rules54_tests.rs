//! Untap steps of other players (rule 502.3).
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
fn a_rule_of_an_untap_step_binds_the_named_players() {
    for (type_line, text) in [
        (
            "Plane — Dominaria",
            "All permanents untap during each player's untap step.",
        ),
        (
            "Sorcery",
            "Tap all creatures target player controls. Those creatures don't untap during that \
             player's next untap step.",
        ),
        (
            "Instant",
            "Creatures don't untap during target player's next untap step.",
        ),
    ] {
        accepted(type_line, text);
    }
    // "Each opponent's" is not "each other player's" in a game of teams.
    assert!(
        !refusals(
            "Ongoing Scheme",
            "Untap all permanents you control during each opponent's untap step."
        )
        .is_empty()
    );
}
