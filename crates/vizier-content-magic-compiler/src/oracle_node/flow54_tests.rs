//! Single operations of a resolution (lane flow54).
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};

fn source(type_line: &str, oracle_text: &str) -> CardSource {
    let creature = type_line.contains("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f054",
        "name": "Node Probe", "layout": "normal", "mana_cost": "{1}",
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

/// The actor chooses the host of an attachment as the ability resolves (CR
/// 608.2d). A host chosen for each attachment is still refused.
#[test]
fn a_host_is_chosen_from_a_set() {
    for text in [
        "When this creature enters, create a 1/1 white Kor Soldier creature token. You may attach an Equipment you control to it.",
        "When this creature enters, attach all Auras enchanting target permanent to another permanent with the same controller.",
    ] {
        compile("Creature — Bear", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    let text =
        "For each Aura and Equipment you control, you may attach it to a creature you control.";
    let found = compile("Instant", text).expect_err(text);
    assert!(found.contains("choice of the attachment host"), "{found}");
}

/// Each recipient gets the number that is read from it (CR 122.6). A choice
/// of up to that many is still refused.
#[test]
fn each_recipient_gets_its_own_number_of_counters() {
    let text = "When this creature enters, for each creature you control with power greater than that creature's base power, put a number of +1/+1 counters on that creature equal to the difference.";
    compile("Creature — Bear", text).unwrap_or_else(|error| panic!("{text}: {error}"));
}
