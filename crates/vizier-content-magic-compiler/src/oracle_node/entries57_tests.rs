//! Accepted readings and near misses of counter replacements by a cause.
use super::{CompilePath, tests::probe_source};

fn lowers(text: &str) -> bool {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source("Artifact Creature — Insect", text);
    let (path, result) = grammar.compile_with_path(&source, &rules);
    path == CompilePath::Node && result.is_ok()
}

/// Only a modular triggered ability is a cause that a counter rule can name
/// (rule 702.43a).
#[test]
fn a_counter_rule_can_name_modular_as_its_cause() {
    assert!(lowers(
        "If a modular triggered ability would put one or more +1/+1 counters on a \
         creature you control, that many plus one +1/+1 counters are put on it instead."
    ));
    assert!(!lowers(
        "If a modular triggered ability would put one or more +1/+1 counters on a \
         creature you control, twice that many +1/+1 counters are put on it instead."
    ));
}

/// The counter rule that replaces a destruction names another creature of the
/// controller, not the permanent itself.
#[test]
fn a_counter_rule_can_replace_the_destruction_of_another_creature() {
    assert!(lowers(
        "If another creature you control with a +1/+1 counter on it would be \
         destroyed, instead remove all +1/+1 counters from it and all damage \
         already dealt to it is healed."
    ));
    assert!(!lowers(
        "If a creature you control with a +1/+1 counter on it would be destroyed, \
         instead remove all +1/+1 counters from it and all damage already dealt \
         to it is healed."
    ));
}

/// "That player or a permanent that player controls" is one player that the
/// event names, so both halves of the set must name them.
#[test]
fn a_doubling_can_name_the_damaged_player_and_their_permanents() {
    assert!(lowers(
        "Whenever this creature deals combat damage to a player, until your next \
         turn, if a source would deal damage to that player or a permanent that \
         player controls, it deals double that damage instead."
    ));
    assert!(!lowers(
        "Whenever this creature deals combat damage to a player, until your next \
         turn, if a source would deal damage to that player or a permanent you \
         control, it deals double that damage instead."
    ));
}

/// Damage that is not dealt can have other instructions in its place: they
/// read "that many" and the one that would have been dealt the damage.
#[test]
fn instructions_can_run_in_place_of_damage() {
    assert!(lowers(
        "If damage would be dealt to a player, that player exiles that many \
         cards from the top of their library instead."
    ));
    assert!(lowers(
        "If a source you control would deal noncombat damage to a creature an \
         opponent controls, put that many -1/-1 counters on that creature instead."
    ));
}

/// The amount that a rule adds can be the power of its source or the counters
/// on it. A count of other things stays refused.
#[test]
fn a_damage_rule_can_add_a_number_of_its_source() {
    assert!(lowers(
        "If a source you control would deal damage to an opponent or a permanent an \
         opponent controls, it deals that much damage plus an amount of damage equal \
         to the number of fire counters on this creature instead."
    ));
    assert!(!lowers(
        "If a source you control would deal damage to an opponent or a permanent an \
         opponent controls, it deals that much damage plus an amount of damage equal \
         to the number of creatures you control instead."
    ));
}

/// A damage rule can name the player that its source holds. A permanent of
/// another player than that one is not beside them.
#[test]
fn a_damage_rule_can_name_the_chosen_player() {
    assert!(lowers(
        "As this creature enters, choose a player.\nIf a source would deal damage \
         to the chosen player or a permanent they control, it deals double that \
         damage instead."
    ));
    assert!(!lowers(
        "As this creature enters, choose a player.\nIf a source would deal damage \
         to the chosen player or a permanent you control, it deals double that \
         damage instead."
    ));
}

/// Combat damage from unblocked creatures can go to the untapped source. A
/// rule about noncombat damage has no such condition.
#[test]
fn an_untapped_source_can_take_combat_damage() {
    assert!(lowers(
        "As long as this creature is untapped, all combat damage that would be \
         dealt to you by unblocked creatures is dealt to this creature instead."
    ));
    assert!(!lowers(
        "As long as this creature is untapped, all noncombat damage that would be \
         dealt to you by creatures is dealt to this creature instead."
    ));
}
