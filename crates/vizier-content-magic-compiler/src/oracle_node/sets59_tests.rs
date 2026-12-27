//! Readings of filters, sets and values.

fn compiles(text: &str) -> bool {
    crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(
            &serde_json::from_value(serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000059",
                "name": "Node Probe",
                "layout": "normal",
                "mana_cost": "{1}",
                "type_line": "Artifact",
                "oracle_text": text,
            }))
            .unwrap(),
            &crate::default_ruleset().unwrap(),
        )
        .1
        .is_ok()
}

/// "Pay X {E}" is a counted cost part: the announced X is the number of
/// energy counters (rules 107.14 and 601.2b). Energy that the game counts
/// has no announcement.
#[test]
fn an_energy_cost_of_the_announced_x() {
    assert!(compiles(
        "{3}, {T}, Pay X {E}, Sacrifice this artifact: Destroy target nonland permanent with \
         mana value X. Activate only as a sorcery."
    ));
    assert!(!compiles(
        "{T}, Pay an amount of {E} equal to the number of creatures you control: Draw a card."
    ));
}
