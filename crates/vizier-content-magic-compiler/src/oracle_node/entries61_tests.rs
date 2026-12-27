//! Accepted readings and near misses of damage and entry replacements.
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

/// Damage of a spell of the chosen color goes to the controller of that spell
/// (rule 614.9). The color must be one that the permanent chose as it entered.
#[test]
fn spells_of_the_chosen_color_have_their_damage_turned_back() {
    compiles(
        "Enchantment",
        "As this enchantment enters, choose a color.\nIf an instant or sorcery spell of the \
         chosen color would deal damage to you, it deals that damage to its controller instead.",
    )
    .unwrap();
    compiles(
        "Enchantment",
        "If an instant or sorcery spell of the chosen color would deal damage to you, it deals \
         that damage to its controller instead.",
    )
    .unwrap_err();
}
