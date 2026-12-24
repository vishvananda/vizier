//! Faults that the scenario writers found on printed cards.

use super::NodeCapability;
use super::tests::{audit, probe_source};

/// Rule 120.1. One damage event damages several opponents, and each card asks
/// for their number. The lowering names what it cannot count yet.
#[test]
fn a_number_of_damaged_opponents_names_its_engine_gap() {
    for text in [
        "Whenever one or more Pirates you control deal damage to your opponents, you create a Treasure token for each opponent dealt damage.",
        "Whenever one or more Zombies you control deal combat damage to one or more of your opponents, you may draw cards equal to the number of opponents dealt damage this way. If you do, discard that many cards.",
    ] {
        let audits = audit("Creature", text);
        let gap = NodeCapability::Engine("players that an object damaged, for this instruction");
        assert!(
            audits
                .iter()
                .flat_map(|audit| &audit.refusals)
                .any(|refusal| refusal.capability == gap),
            "{text} {audits:?}"
        );
    }
}

#[test]
fn an_amount_for_one_damaged_player_and_a_group_without_an_amount_lower() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Whenever one or more creatures you control with trample deal combat damage to a player, create an X/X green Dinosaur Beast creature token with trample, where X is the amount of damage those creatures dealt to that player.",
        "Whenever one or more Pirates you control deal damage to your opponents, you create a Treasure token.",
    ] {
        let (_, result) = grammar.compile_with_path(&probe_source("Creature", text), &rules);
        assert!(result.is_ok(), "{text}: {result:?}");
    }
}

/// Rule 315.5: a conspiracy functions only in the command zone, where the
/// engine starts no card. Its static ability would do nothing on a
/// battlefield, so the card does not compile.
#[test]
fn a_conspiracy_is_refused() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "Each creature you control assigns combat damage equal to its toughness rather than its power.";
    let (_, result) = grammar.compile_with_path(&probe_source("Conspiracy", text), &rules);
    assert!(result.is_err(), "{result:?}");
    let (_, result) = grammar.compile_with_path(&probe_source("Enchantment", text), &rules);
    assert!(result.is_ok(), "{result:?}");
}

/// Rules 614.1a and 616.1. A change of a number of counters or of tokens is a
/// rule of a permanent. One whose filter reads the permanent itself is refused,
/// because a rule has no receiver for it.
#[test]
fn a_change_of_a_number_of_counters_or_tokens_lowers() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "If an effect would put one or more counters on a permanent you control, it puts twice that many of those counters on that permanent instead.",
        "If an effect would create one or more tokens under your control, it creates twice that many of those tokens instead.",
        "If one or more +1/+1 counters would be put on a creature you control, that many plus one +1/+1 counters are put on it instead.",
        "If one or more tokens would be created under your control, those tokens plus that many 1/1 green Squirrel creature tokens are created instead.",
    ] {
        let (_, result) = grammar.compile_with_path(&probe_source("Enchantment", text), &rules);
        assert!(result.is_ok(), "{text}: {result:?}");
    }
    let text = "If one or more +1/+1 counters would be put on another creature you control, that many plus one +1/+1 counters are put on it instead.";
    let (_, result) = grammar.compile_with_path(&probe_source("Enchantment", text), &rules);
    assert!(result.is_err(), "{result:?}");
}
