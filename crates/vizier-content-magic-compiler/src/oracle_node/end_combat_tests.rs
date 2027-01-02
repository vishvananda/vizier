use super::CompilePath;
use super::tests::probe_source;

fn actions(text: &str) -> String {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source("Instant", text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    format!("{:?}", result.unwrap())
}

#[test]
fn the_end_of_the_combat_phase_is_not_the_end_of_the_turn() {
    let combat = actions(
        "End the combat phase. (Remove all attackers and blockers from combat. Exile all spells \
         and abilities from the stack, including this spell.)",
    );
    assert!(combat.contains("EndCombatPhase"), "{combat}");
    assert!(!combat.contains("EndTheTurn"), "{combat}");
    let turn = actions("End the turn.");
    assert!(!turn.contains("EndCombatPhase"), "{turn}");
}
