//! Readings of Oracle Grammar 0.34.0: permissions to play and cast.

use super::CompilePath;

fn compile(type_line: &str, text: &str) -> Result<(), String> {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000058",
        "name":"Node Probe","layout":"normal","mana_cost":"{2}",
        "type_line":type_line,"oracle_text":text
    }))
    .expect("card source");
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    result.map(drop).map_err(|refused| format!("{refused:?}"))
}

#[test]
fn a_permission_for_an_exile_record_waives_the_mana_cost() {
    let text = "At the beginning of your upkeep, exile the top card of your library face down.\n\
                Once during each of your turns, you may play a land or cast a spell from among \
                the cards exiled with this enchantment without paying its mana cost.";
    assert_eq!(compile("Legendary Enchantment", text), Ok(()));
}

#[test]
fn a_permission_for_the_graveyard_keeps_the_mana_cost() {
    let text = "You may cast creature spells from your graveyard without paying their mana costs.";
    let refused = compile("Artifact", text).expect_err(text);
    assert!(
        refused.contains("election to cast without paying the mana cost"),
        "{refused}"
    );
}
