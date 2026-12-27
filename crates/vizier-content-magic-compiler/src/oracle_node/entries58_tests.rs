//! Accepted readings and near misses of replacements and prevention.
use super::{CompilePath, tests::probe_source};

fn compiles(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (path, result) = grammar.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|refusal| format!("{refusal:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

/// One amount for the player and their permanents is one effect that the
/// player divides (rule 615.7).
#[test]
fn a_shared_amount_names_the_player_and_their_permanents() {
    compiles(
        "Instant",
        "The next 2 damage that a source of your choice would deal to you and/or permanents \
         you control this turn is dealt to any target instead.",
    )
    .unwrap();
}
