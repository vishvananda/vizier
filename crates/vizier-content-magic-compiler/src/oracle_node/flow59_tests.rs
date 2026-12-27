//! Choices and players of the lane's list: what lowers and its near misses.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};

fn compile(oracle_text: &str) -> Result<crate::CompiledCard, String> {
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f059",
        "name": "Flow Probe", "layout": "normal", "mana_cost": "{1}",
        "type_line": "Creature", "oracle_text": oracle_text, "keywords": [],
        "power": "1", "toughness": "1"
    }))
    .unwrap();
    let rules = default_ruleset().unwrap();
    OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &rules)
        .map_err(|coverage| format!("{coverage:?}"))
}

/// "You choose one of them" among the players with the lowest life total is a
/// choice of the resolution (CR 608.2d). A mana ability cannot wait for it
/// (CR 605.3b).
#[test]
fn a_resolution_chooses_among_the_players_with_the_lowest_life() {
    let text = "At the beginning of your upkeep, the player with the lowest life total gains control of this creature. If two or more players are tied for lowest life total, you choose one of them, and that player gains control of this creature.";
    compile(text).unwrap_or_else(|error| panic!("{error}"));
    let text = "{T}: Add {G}. The player with the lowest life total gains control of this creature. If two or more players are tied for lowest life total, you choose one of them, and that player gains control of this creature.";
    let found = compile(text).expect_err(text);
    assert!(found.contains("choice of one player from a set"), "{found}");
}
