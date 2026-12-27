//! Created and delayed triggers of the first worker of this module.

use super::CompilePath;

const RETURNS: &str = "At the beginning of your end step, you may exile this creature. If you do, return it to the battlefield under its owner's control at the beginning of your next upkeep. It gains haste.";

fn lowers(type_line: &str, text: &str) -> bool {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = super::tests::probe_source(type_line, text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    path == CompilePath::Node && result.is_ok()
}

/// The source of the haste effect is no second object of the delayed
/// trigger, which returns the paid card.
#[test]
fn a_paid_card_returns_with_a_keyword() {
    assert!(lowers("Creature — Spirit", RETURNS));
}
