//! Sequences, decisions and results of earlier instructions.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};

fn source(type_line: &str, oracle_text: &str) -> CardSource {
    let creature = type_line.contains("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f053",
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

/// "An opponent cast a spell" and "it's not your turn" ask about one member
/// of a set, and the set as one answers (CR 608.2c).
#[test]
fn a_test_of_some_player_reads_the_set() {
    for text in [
        "Creatures you control get +2/+0 until end of turn. If it's not your turn, untap those creatures.",
        "Draw a card. Take an extra turn after this one if an opponent cast a blue spell this turn.",
    ] {
        compile("Instant", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// A protector is a property of one player, which no set rewrite reads.
#[test]
fn another_test_of_some_player_stays_refused() {
    let text =
        "Choose target battle. If an opponent protects it, remove three defense counters from it.";
    let found = compile("Sorcery", text).expect_err(text);
    assert!(found.contains("some player"), "{found}");
}

/// "Those cards" of a grouped event are its members (CR 603.2c). A move of the
/// program itself has no such members.
#[test]
fn a_measure_of_those_cards_reads_the_members_of_the_event() {
    let text = "Whenever one or more cards leave your graveyard, you may create a 1/1 black and green Insect creature token, then put a number of +1/+1 counters on it equal to the greatest mana value among those cards. Do this only once each turn.";
    compile("Creature — Insect", text).unwrap_or_else(|error| panic!("{error}"));
    let text = "When this creature enters, you mill three cards, then you lose life equal to the total mana value of those cards.";
    assert!(compile("Creature — Insect", text).is_err());
}
