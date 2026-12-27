//! Dice, sequences, added phases, copies, tokens and batches.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};

fn source(type_line: &str, oracle_text: &str) -> CardSource {
    let creature = type_line.contains("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f057",
        "name": "Flow Probe", "layout": "normal", "mana_cost": "{1}",
        "type_line": type_line, "oracle_text": oracle_text, "keywords": [],
        "power": creature.then_some("1"), "toughness": creature.then_some("1")
    }))
    .unwrap()
}

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let rules = default_ruleset().unwrap();
    OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source(type_line, text), &rules)
        .map_err(|coverage| format!("{coverage:?}"))
}

/// A roll of several dice of at most six sides counts each face (CR 706.2).
#[test]
fn a_count_of_the_dice_that_show_a_face() {
    let text = "{T}: Roll X six-sided dice, where X is the number of Bobbleheads you control. Create a tapped Treasure token for each even result. If you rolled 6 exactly seven times, you win the game.";
    compile("Artifact", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let larger = text.replace("six-sided", "twenty-sided");
    assert!(compile("Artifact", &larger).is_err(), "{larger}");
}
