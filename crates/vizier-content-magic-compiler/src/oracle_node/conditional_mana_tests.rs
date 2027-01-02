use super::CompilePath;
use super::tests::probe_source;

fn compile(text: &str) -> Result<String, String> {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source("Creature", text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    result
        .map(|card| format!("{card:?}"))
        .map_err(|error| format!("{error:?}"))
}

#[test]
fn a_condition_decides_the_amount_of_one_named_color() {
    let card = compile(
        "{T}: Add one mana of any color. If you control a creature with power 4 or greater, \
         add two mana of any one color instead.",
    )
    .expect("lowers");
    assert!(card.contains("AddValidatedResource"), "{card}");
}

#[test]
fn branches_of_different_colors_stay_refused() {
    compile(
        "{T}: Add {G}. If you control a creature with power 4 or greater, add two mana of any \
         one color instead.",
    )
    .expect_err("the two branches offer other colors");
}
