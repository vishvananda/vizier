use super::CompilePath;
use super::tests::probe_source;

fn compile(text: &str) -> String {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source("Instant", text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    format!("{:?}", result.expect("lowers"))
}

#[test]
fn face_down_creatures_are_inspected_one_by_one() {
    let card = compile("Look at each face-down creature that's attacking or blocking.");
    assert!(card.contains("InspectObject"), "{card}");
}
