//! Loops and choices of several players.

use super::tests::probe_source;

#[test]
fn a_token_and_its_counters_lower_as_one_visit_of_each_player() {
    let text = "Exile all creatures. Each player creates a 0/0 green and blue Fractal creature \
                token and puts a number of +1/+1 counters on it equal to the total power of \
                creatures they controlled that were exiled this way.";
    let source = probe_source("Sorcery", text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (_, result) = compiler.compile_with_path(&source, &rules);
    assert!(result.is_ok(), "{:?}", compiler.audit_nodes(&source));
}

#[test]
fn a_payment_of_life_for_each_creature_lowers() {
    let text = "For each creature, its controller sacrifices it unless they pay 2 life.";
    let source = probe_source("Sorcery", text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (_, result) = compiler.compile_with_path(&source, &rules);
    assert!(result.is_ok(), "{:?}", compiler.audit_nodes(&source));
}
