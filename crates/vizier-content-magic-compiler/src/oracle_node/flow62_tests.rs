//! Attacked players, halved life totals and counted sacrifices on a
//! permanent spell: what lowers and its near misses.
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

/// The life total of up to one player becomes half the starting total
/// (CR 119.5).
#[test]
fn up_to_one_player_gets_a_halved_life_total() {
    let text = "When Flow Probe enters, up to one target player's life total becomes half their starting life total, rounded down.";
    compile("Creature — Bear", text).unwrap_or_else(|error| panic!("{error}"));
}

/// A permanent spell takes the sacrifice that only lowers its price
/// (CR 118.8 and 601.2f).
#[test]
fn a_permanent_spell_takes_a_counted_sacrifice_that_reduces_its_cost() {
    let text = "As an additional cost to cast this spell, you may sacrifice any number of creatures. This spell costs {2} less to cast for each creature sacrificed this way.";
    compile("Creature — Bear", text).unwrap_or_else(|error| panic!("{error}"));
}

/// The mana symbols of a revealed set are counted for one color
/// (CR 700.5 and 701.20a).
#[test]
fn the_mana_symbols_of_the_revealed_cards_lower() {
    let text = "Reveal the top ten cards of your library. For each blue mana symbol in the mana costs of the revealed cards, target opponent mills a card. Then put the cards you revealed this way on the bottom of your library in any order.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
}

/// A party counted again after a life loss lowers (CR 700.8).
#[test]
fn a_party_count_after_a_life_loss_lowers() {
    let text = "Whenever Flow Probe attacks, defending player loses X life and you create X Treasure tokens, where X is the number of creatures in your party.";
    compile("Creature — Bear", text).unwrap_or_else(|error| panic!("{error}"));
}

/// An attack on a player with less life than the attacker (CR 603.2).
#[test]
fn an_attack_on_a_poorer_player_lowers() {
    let text = "Whenever an opponent attacks a player with a lower life total than them, the attacking player loses 3 life and you proliferate.";
    compile("Creature — Bear", text).unwrap_or_else(|error| panic!("{error}"));
}

/// An activated ability learns (CR 701.48a).
#[test]
fn an_activated_ability_learns() {
    let text = "{2}, Sacrifice this creature: Learn.";
    compile("Creature — Bear", text).unwrap_or_else(|error| panic!("{error}"));
}

/// Two sets change their tapped state together (CR 608.2c).
#[test]
fn a_tap_and_an_untap_of_two_sets_lower_together() {
    let text = "Simultaneously untap all tapped creatures and tap all untapped creatures.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
}
