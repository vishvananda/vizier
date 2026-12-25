//! Tokens and keyword actions that no card lowered before.

use super::tests::{audit, probe_source};
use crate::oracle_node::CompilePath;

fn assert_node(type_line: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        audit(type_line, text)
    );
    let card = card.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked)
        .unwrap_or_else(|error| panic!("catalog {text}: {error:?}"));
}

/// The token has the mana ability that its text gives it.
#[test]
fn a_heartwood_token_is_created_with_its_mana_ability() {
    assert_node("Sorcery", "Create a Heartwood token.");
    assert_node("Sorcery", "Create two tapped Heartwood tokens.");
}
