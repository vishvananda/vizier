//! Tests of the readings of filters, sets, values and comparisons.

use super::CompilePath;
use super::tests::probe_source;
use crate::OracleGrammarCompiler;

fn compile(type_line: &str, text: &str) -> (CompilePath, Result<(), String>) {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    (
        path,
        result.map(drop).map_err(|coverage| format!("{coverage:?}")),
    )
}

fn accepts(type_line: &str, text: &str) {
    let (path, result) = compile(type_line, text);
    assert_eq!(path, CompilePath::Node, "{text}");
    assert_eq!(result, Ok(()), "{text}");
}

fn refuses(type_line: &str, text: &str) {
    let (_, result) = compile(type_line, text);
    assert!(result.is_err(), "accepted {text}");
}

#[test]
fn a_delayed_trigger_keeps_the_mana_value_of_a_countered_spell() {
    accepts(
        "Instant",
        "Counter target spell. At the beginning of your next main phase, add an amount of {C} equal to that spell's mana value.",
    );
}

#[test]
fn a_later_target_shares_one_of_the_listed_types_with_an_earlier_one() {
    accepts(
        "Sorcery",
        "Exchange control of target artifact or creature and another target permanent that shares one of those types with it. (This effect lasts indefinitely.)",
    );
}

#[test]
fn a_landwalk_of_each_basic_land_type_is_one_grant_for_each_type() {
    accepts(
        "Creature — Treefolk",
        "Domain — For each basic land type among lands you control, this creature has landwalk of that type. (It can't be blocked as long as defending player controls a land of that type.)",
    );
}

#[test]
fn a_creature_above_its_base_power_is_a_state_of_the_creature() {
    accepts(
        "Creature — Human Soldier",
        "At the beginning of your end step, if you control a creature with power greater than its base power, create a 1/1 white Soldier creature token.",
    );
    refuses(
        "Creature — Human Soldier",
        "At the beginning of your end step, if you control a creature with toughness greater than its base toughness, create a 1/1 white Soldier creature token.",
    );
}

#[test]
fn a_counter_that_takes_two_power_and_one_toughness_is_a_counter_kind() {
    accepts(
        "Instant",
        "Distribute two -2/-1 counters among one or two target creatures.",
    );
}

#[test]
fn a_condition_of_the_card_selects_the_offered_cards() {
    accepts(
        "Artifact Creature — Golem",
        "Whenever this creature deals combat damage to a player, you may cast your commander from the command zone without paying its mana cost.",
    );
}
