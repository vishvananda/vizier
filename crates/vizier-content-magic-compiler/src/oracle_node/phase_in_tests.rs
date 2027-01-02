use super::CompilePath;
use super::tests::probe_source;

fn compile(text: &str) -> Option<String> {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source("Instant", text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    result.ok().map(|card| format!("{card:?}"))
}

#[test]
fn phasing_in_and_out_happen_by_two_actions_of_one_instruction() {
    let card = compile(
        "Simultaneously, all phased-out creatures phase in and all creatures with phasing \
         phase out.",
    )
    .expect("lowers");
    assert!(card.contains("PhaseInCreatures"), "{card}");
    assert!(card.contains("PhaseOutObjects"), "{card}");
}
