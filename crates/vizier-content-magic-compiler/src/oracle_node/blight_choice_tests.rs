use super::CompilePath;
use super::tests::probe_source;

#[test]
fn a_blight_by_the_targeted_player_is_that_players_choice_of_creature() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Creature",
        "{T}: Target opponent blights 2. Activate only as a sorcery.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = format!("{:?}", result.expect("lowers"));
    assert!(card.contains("CounterChange"), "{card}");
    assert!(!card.contains("PerformBlight"), "{card}");
}
