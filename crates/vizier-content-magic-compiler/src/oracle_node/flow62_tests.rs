//! Attacked players, halved life totals and counted sacrifices on a
//! permanent spell: what lowers.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};

fn compile(type_line: &str, oracle_text: &str) -> Result<crate::CompiledCard, String> {
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f062",
        "name": "Flow Probe", "layout": "normal", "mana_cost": "{6}{B}{B}",
        "type_line": type_line, "oracle_text": oracle_text, "keywords": [],
        "power": "2", "toughness": "2"
    }))
    .unwrap();
    let rules = default_ruleset().unwrap();
    OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &rules)
        .map_err(|coverage| format!("{coverage:?}"))
}

/// "Attacking a player" reads any attacked player, and not a planeswalker
/// (CR 508.5).
#[test]
fn a_filter_for_creatures_that_attack_a_player_lowers() {
    let text = "Whenever Flow Probe attacks, each creature you control attacking a player gets +1/+0 until end of turn for each creature that player controls.";
    compile("Creature — Bear", text).unwrap_or_else(|error| panic!("{error}"));
}
