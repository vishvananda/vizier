//! Accepted readings and near misses of static, replacement and entry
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
fn a_granted_trigger_names_the_object_that_grants_it() {
    let attacks = "Equipped creature has \"Whenever this creature attacks, you may sacrifice \
                   Node Probe. When you do, this creature deals 1 damage to any target.\"\n\
                   Equip {1}";
    compiles("Artifact — Equipment", attacks).unwrap();
    // The engine captures the grantor only as the object attacks or as a
    // turn step begins.
    let dies = "Equipped creature has \"When this creature dies, you may sacrifice Node \
                Probe.\"\nEquip {1}";
    let refusal = compiles("Artifact — Equipment", dies).unwrap_err();
    assert!(
        refusal.contains("granting object at this event"),
        "{refusal}"
    );
}
