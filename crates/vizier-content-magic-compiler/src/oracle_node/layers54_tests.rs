//! Accepted readings and near misses of face-down entries, static and entry
//! abilities.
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

#[test]
fn a_player_manifests_the_top_card_of_another_library() {
    let text = "At the beginning of each opponent's upkeep, you manifest the top card \
                of that player's library. (Put it onto the battlefield face down as a \
                2/2 creature. Turn it face up any time for its mana cost if it's a \
                creature card.)";
    compiles("Creature — Ape", text).unwrap();
}
