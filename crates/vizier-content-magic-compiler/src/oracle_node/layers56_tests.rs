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

#[test]
fn a_dies_trigger_returns_its_card_transformed_and_attached() {
    let attached = "When this creature dies, return it to the battlefield transformed under \
                    your control attached to target creature or planeswalker an opponent \
                    controls.";
    compiles("Creature — Spirit", attached).unwrap();
    // A flipped return still has no face of its own.
    let flipped = "When this creature dies, return it to the battlefield flipped.";
    let refusal = compiles("Creature — Spirit", flipped).unwrap_err();
    assert!(
        refusal.contains("entry face by a resolving move"),
        "{refusal}"
    );
}

#[test]
fn a_static_condition_counts_the_auras_of_its_source() {
    let exact = "As long as this creature is enchanted by exactly two Auras, it has base \
                 power and toughness 5/5 and vigilance.";
    compiles("Creature — Treefolk", exact).unwrap();
}
