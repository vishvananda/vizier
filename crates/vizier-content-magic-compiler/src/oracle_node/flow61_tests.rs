//! Control of another player (rule 723): what lowers and its near misses.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};

fn compile(type_line: &str, oracle_text: &str) -> Result<crate::CompiledCard, String> {
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f061",
        "name": "Flow Probe", "layout": "normal", "mana_cost": "{1}",
        "type_line": type_line, "oracle_text": oracle_text, "keywords": []
    }))
    .unwrap();
    let rules = default_ruleset().unwrap();
    OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &rules)
        .map_err(|coverage| format!("{coverage:?}"))
}

/// Control for the next turn lowers (CR 723.1). Control for a combat phase
/// has no span yet.
#[test]
fn control_of_the_next_turn_lowers_and_of_a_combat_does_not() {
    let text = "You control target player during that player's next turn. (You see all cards that player could see and make all decisions for them.)";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
    let text = "As an additional cost to cast this spell, you may waterbend {10}.\nYou control target opponent during their next combat phase. If this spell's additional cost was paid, you control that player during their next turn instead. (You see all cards that player could see and make all decisions for them.)\nExile Flow Probe.";
    let found = compile("Instant", text).expect_err(text);
    assert!(
        found.contains("control of a player during their combat"),
        "{found}"
    );
}

/// An extra turn after the named turn lowers (CR 500.7).
#[test]
fn an_extra_turn_after_the_controlled_turn_lowers() {
    let text = "When you cast this spell, you gain control of target opponent during that player's next turn. After that turn, that player takes an extra turn.";
    compile("Enchantment", text).unwrap_or_else(|error| panic!("{error}"));
}
