//! Faults that printed card scenarios found.
use super::CompilePath;
use super::tests::probe_source;

fn resolution(text: &str) -> vizier_rules::Program {
    let rules = crate::default_ruleset().expect("ruleset");
    let grammar = crate::OracleGrammarCompiler::shared().expect("grammar");
    let (path, result) =
        grammar.compile_with_path(&probe_source("Creature — Insect", text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    result.expect(text).abilities[0].program.clone()
}

/// A damage trigger stores the damaged player. Time travel acts for the
/// controller of the ability (rule 701.56a).
#[test]
fn time_travel_after_damage_keeps_its_controller() {
    let program = resolution("Whenever Node Probe deals combat damage to a player, time travel.");
    assert_eq!(
        vizier_content_magic::trigger_controller_parameter(&program),
        program.parameters.first().copied()
    );
    assert_eq!(
        vizier_content_magic::time_travel::repetitions(&program),
        Some(1)
    );
    let entry = resolution("When Node Probe enters, time travel.");
    assert!(entry.captures.is_empty());
    assert_eq!(
        vizier_content_magic::time_travel::repetitions(&entry),
        Some(1)
    );
}
