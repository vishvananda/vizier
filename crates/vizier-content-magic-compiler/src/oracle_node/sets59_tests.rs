//! Readings of filters, sets and values.

fn compiles(text: &str) -> bool {
    compiles_as("Artifact", text)
}

fn compiles_as(type_line: &str, text: &str) -> bool {
    let mut card = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000059",
        "name": "Node Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": type_line,
        "oracle_text": text,
    });
    if type_line.starts_with("Creature") {
        card["power"] = "1".into();
        card["toughness"] = "1".into();
    }
    crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(
            &serde_json::from_value(card).unwrap(),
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

/// A static value reads the power of a card in a graveyard, which the layers
/// of permanents do not change, and the commanders in every zone. The hidden
/// cards of a hand that a filter describes stay refused.
#[test]
fn a_static_value_over_graveyard_cards_and_commanders() {
    assert!(compiles_as(
        "Creature — Insect",
        "This creature gets +X/+0, where X is the greatest power among creature cards in your \
         graveyard."
    ));
    assert!(compiles_as(
        "Artifact — Equipment",
        "Equipped creature gets +X/+X, where X is the greatest mana value among your \
         commanders.\nEquip {4}"
    ));
    assert!(!compiles_as(
        "Creature — Insect",
        "This creature gets +X/+0, where X is the greatest power among creature cards in your \
         hand."
    ));
}
