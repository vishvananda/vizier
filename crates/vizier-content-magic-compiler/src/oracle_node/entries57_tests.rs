//! Accepted readings and near misses of counter replacements by a cause.
use super::{CompilePath, tests::probe_source};

fn lowers(text: &str) -> bool {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source("Artifact Creature — Insect", text);
    let (path, result) = grammar.compile_with_path(&source, &rules);
    path == CompilePath::Node && result.is_ok()
}

/// Only a modular triggered ability is a cause that a counter rule can name
/// (rule 702.43a).
#[test]
fn a_counter_rule_can_name_modular_as_its_cause() {
    assert!(lowers(
        "If a modular triggered ability would put one or more +1/+1 counters on a \
         creature you control, that many plus one +1/+1 counters are put on it instead."
    ));
    assert!(!lowers(
        "If a modular triggered ability would put one or more +1/+1 counters on a \
         creature you control, twice that many +1/+1 counters are put on it instead."
    ));
}

/// The counter rule that replaces a destruction names another creature of the
/// controller, not the permanent itself.
#[test]
fn a_counter_rule_can_replace_the_destruction_of_another_creature() {
    assert!(lowers(
        "If another creature you control with a +1/+1 counter on it would be \
         destroyed, instead remove all +1/+1 counters from it and all damage \
         already dealt to it is healed."
    ));
    assert!(!lowers(
        "If a creature you control with a +1/+1 counter on it would be destroyed, \
         instead remove all +1/+1 counters from it and all damage already dealt \
         to it is healed."
    ));
}
