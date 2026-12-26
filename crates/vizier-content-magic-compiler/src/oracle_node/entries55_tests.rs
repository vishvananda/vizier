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

/// A look at one opponent's hand comes before the choice (rule 614.12a). A
/// look without a choice stays refused.
#[test]
fn a_hand_is_looked_at_before_an_entry_choice() {
    compiles(
        "Artifact",
        "As this artifact enters, look at an opponent's hand, then choose any card name.",
    )
    .unwrap();
    compiles(
        "Creature — Spider",
        "As this creature enters, look at an opponent's hand, then choose a card type other \
         than creature.",
    )
    .unwrap();
    let alone = "As this artifact enters, look at an opponent's hand.";
    assert!(compiles("Artifact", alone).is_err());
}

/// "Your opponents cast" names the casters of a described cost change.
#[test]
fn a_cost_change_can_name_the_spells_that_opponents_cast() {
    compiles(
        "Creature — Human Soldier",
        "Creature spells your opponents cast cost {2} more to cast.",
    )
    .unwrap();
}
