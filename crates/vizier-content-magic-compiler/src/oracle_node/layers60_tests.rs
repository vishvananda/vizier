//! Printed readings of attachments, words and moves, each with a near miss.

use super::CompilePath;

fn compiles(type_line: &str, text: &str) -> bool {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000006001", "name":"Printed Reading",
        "layout":"normal", "mana_cost":"{4}", "type_line":type_line, "keywords":[],
        "power":"1", "toughness":"1", "oracle_text":text
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    path == CompilePath::Node && result.is_ok()
}

/// A permanent can be unattached by any instruction (rule 701.3d). The
/// instruction that unattaches the attachments of another object is another
/// action.
#[test]
fn an_instruction_unattaches_a_permanent() {
    assert!(compiles(
        "Enchantment — Aura",
        "Flash\nEnchant artifact, creature, or planeswalker\nWhen this Aura enters, tap enchanted permanent. If it's an Equipment, unattach it.\nEnchanted permanent loses all abilities and doesn't untap during its controller's untap step."
    ));
    let equipment = "Equipped creature gets +1/+0.\nWhen equipped creature deals combat damage to a player, unattach this Equipment, then draw a card.\nEquip {1}";
    assert!(compiles("Artifact — Equipment", equipment));
    assert!(!compiles(
        "Artifact Creature — Construct",
        "When this creature attacks, unattach all Equipment from target creature you control, then draw a card."
    ));
}
