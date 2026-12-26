//! Accepted readings and near misses of replacements and prevention.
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

/// The parts of one damage instruction are one damage event, so a creature
/// that any part damaged was dealt damage this way (rule 120.3).
#[test]
fn damaged_this_way_reads_every_part_of_one_instruction() {
    let exile = "If a creature dealt damage this way would die this turn, exile it instead.";
    let parts = "Node Probe deals 2 damage to target creature, 3 damage to another target \
                 creature, and 4 damage to a third target creature.";
    compiles("Sorcery", &format!("{parts} {exile}")).unwrap();
    let two = "Node Probe deals 2 damage to target creature. Node Probe deals 3 damage to \
               target creature.";
    let refusal = compiles("Sorcery", &format!("{two} {exile}")).unwrap_err();
    assert!(
        refusal.contains("damaged recipients of one of several damage instructions"),
        "{refusal}"
    );
}

/// A shared amount for one source needs no recipient; over described sources
/// it stays refused.
#[test]
fn a_next_damage_shield_can_name_only_the_source() {
    compiles(
        "Artifact",
        "{2}: Prevent the next 1 damage that would be dealt by this artifact this turn.",
    )
    .unwrap();
    let many = "{2}: Prevent the next 1 damage that would be dealt by creatures this turn.";
    assert!(compiles("Artifact", many).is_err());
}
