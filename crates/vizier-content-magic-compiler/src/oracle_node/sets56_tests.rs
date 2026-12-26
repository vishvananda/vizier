//! Tests of the readings of targets, conditions and sets that no other
//! module of tests covers.

use super::CompilePath;
use super::tests::probe_source;
use crate::OracleGrammarCompiler;

fn compile(type_line: &str, text: &str) -> (CompilePath, Result<(), String>) {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    (
        path,
        result.map(drop).map_err(|coverage| format!("{coverage:?}")),
    )
}

fn accepts(type_line: &str, text: &str) {
    let (path, result) = compile(type_line, text);
    assert_eq!(path, CompilePath::Node, "{text}");
    assert_eq!(result, Ok(()), "{text}");
}

fn refuses(type_line: &str, text: &str) {
    let (_, result) = compile(type_line, text);
    assert!(result.is_err(), "accepted {text}");
}

#[test]
fn a_number_of_an_earlier_target_bounds_a_later_one() {
    accepts(
        "Enchantment",
        "At the beginning of your upkeep, you may exchange control of target nonland permanent you control and target nonland permanent an opponent controls with equal or lesser mana value.",
    );
    accepts(
        "Creature — Faerie",
        "When this creature enters, you may exchange control of target creature you control and target creature with power less than or equal to that creature's power an opponent controls.",
    );
    // A greater number is no relation that the engine reads.
    refuses(
        "Creature — Faerie",
        "When this creature enters, you may exchange control of target creature you control and target creature with power greater than or equal to that creature's power an opponent controls.",
    );
}
