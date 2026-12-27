//! Printed readings of commanders, moves and granted words, each with a near
//! miss.

use super::CompilePath;

fn compiles(type_line: &str, text: &str) -> bool {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000006201", "name":"Node Probe",
        "layout":"normal", "mana_cost":"{4}", "type_line":type_line, "keywords":[],
        "power":"1", "toughness":"1", "oracle_text":text
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    path == CompilePath::Node && result.is_ok()
}

/// A commander is a designation of a card (rule 903.3): a grant to spells
/// reads it, and so do power and toughness of a group.
#[test]
fn commanders_are_a_described_group() {
    assert!(compiles(
        "Creature — Elemental Wizard",
        "Commander spells you cast have cascade."
    ));
    assert!(compiles(
        "Creature — Elemental",
        "Other commanders you control get +2/+2 and have lifelink."
    ));
    // Only a grant asks with the card at hand.
    assert!(!compiles(
        "Creature — Elemental",
        "Commander spells you cast cost {1} less to cast."
    ));
}

/// "That spell" of a cast trigger states how often it was kicked, which a
/// spell that left the stack still states (rules 608.2h and 702.33e).
#[test]
fn a_cast_trigger_counts_the_kicks_of_its_spell() {
    assert!(compiles(
        "Enchantment",
        "Whenever you cast a kicked spell, you may have this enchantment deal damage to any target equal to the number of times that spell was kicked."
    ));
}
