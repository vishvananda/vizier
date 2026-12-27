//! Created and delayed triggers of the first worker of this module.

use super::CompilePath;

const RETURNS: &str = "At the beginning of your end step, you may exile this creature. If you do, return it to the battlefield under its owner's control at the beginning of your next upkeep. It gains haste.";
const YOURS: &str = "Sacrifice this creature: When target creature is put into your graveyard this turn, return that card to the battlefield.";
const EITHER: &str = "{2}{U}: Whenever a creature you control deals combat damage to a player or planeswalker this turn, draw a card.";
const TAPPED_GROUP: &str =
    "Whenever one or more creatures you control become tapped, you gain 1 life.";
const WATCHES: &str = "Destroy all tapped creatures. Until your next turn, whenever a creature becomes tapped, destroy it.";
const AFTER_A_TAP: &str = "Tap all creatures you control. Until your next turn, whenever a creature becomes tapped, destroy it.";

fn lowers(type_line: &str, text: &str) -> bool {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = super::tests::probe_source(type_line, text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    path == CompilePath::Node && result.is_ok()
}

/// The source of the haste effect is no second object of the delayed
/// trigger, which returns the paid card.
#[test]
fn a_paid_card_returns_with_a_keyword() {
    assert!(lowers("Creature — Spirit", RETURNS));
}

/// The destruction taps nothing that the later trigger could have seen (rule
/// 603.7a). An earlier tap still refuses it.
#[test]
fn a_tap_watcher_may_follow_a_destruction_only() {
    assert!(lowers("Sorcery", WATCHES));
    assert!(!lowers("Sorcery", AFTER_A_TAP));
}

/// "Your graveyard" is a condition that the collector of a created trigger
/// reads.
#[test]
fn a_created_trigger_watches_your_graveyard() {
    assert!(lowers("Creature — Human", YOURS));
}

/// Damage to a player or to a planeswalker is two events of one created
/// watcher.
#[test]
fn a_created_damage_watcher_may_name_both_recipients() {
    assert!(lowers("Creature — Faerie", EITHER));
}

/// Permanents that one change taps are one group (rule 603.2c).
#[test]
fn permanents_that_become_tapped_are_one_group() {
    assert!(lowers("Enchantment", TAPPED_GROUP));
}
