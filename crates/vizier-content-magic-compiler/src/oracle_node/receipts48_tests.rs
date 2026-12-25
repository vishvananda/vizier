//! A later instruction of a resolution reads what an earlier one of the same
//! resolution did (rules 608.2c and 608.2h).

use super::tests::{audit, probe_source};
use crate::oracle_node::CompilePath;

fn assert_node(type_line: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        audit(type_line, text)
    );
    let card = card.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked)
        .unwrap_or_else(|error| panic!("catalog {text}: {error:?}"));
}

fn assert_refused(type_line: &str, text: &str, gap: &str) {
    let audits = audit(type_line, text);
    assert!(format!("{audits:?}").contains(gap), "{text}: {audits:?}");
}

#[test]
fn a_set_is_read_after_any_earlier_instruction() {
    for (type_line, text) in [
        (
            "Enchantment",
            "When this enchantment enters, distribute three +1/+1 counters among one, two, or \
             three target creatures, then you gain life equal to the greatest toughness among \
             creatures you control.",
        ),
        (
            "Creature",
            "At the beginning of combat on your turn, target creature you control gets +1/+0 \
             until end of turn. Then that creature gains menace until end of turn if creatures \
             you control have total power 8 or greater.",
        ),
        (
            "Sorcery",
            "This spell deals 2 damage to each opponent. Each opponent sacrifices a creature \
             with the greatest power among creatures that player controls.",
        ),
        (
            "Sorcery",
            "Destroy all creatures target opponent controls. This spell deals damage to that \
             player equal to their total power.",
        ),
    ] {
        assert_node(type_line, text);
    }
}

/// A mana ability resolves at once, without the instruction evaluator.
#[test]
fn a_mana_ability_does_not_read_a_set_after_an_effect() {
    assert_refused(
        "Creature",
        "{T}: Creatures you control get +1/+1 until end of turn. Add an amount of {G} equal \
         to the greatest power among creatures you control.",
        "object test after an effect of a mana ability",
    );
}

/// The retained choice of a step trigger takes a card only to a hand, so
/// another move asks first and searches in the accepted branch.
#[test]
fn a_step_trigger_may_search_and_put_the_card_onto_the_battlefield() {
    for text in [
        "At the beginning of your end step, you may search your library for a basic land card, \
         put that card onto the battlefield tapped, then shuffle.",
        "At the beginning of your end step, you may search your library for a basic land card, \
         reveal it, put it into your hand, then shuffle.",
    ] {
        assert_node("Creature", text);
    }
}

/// The first ability takes the number of the discarded cards' types, and the
/// reflexive ability reads it (rules 603.12 and 608.2h).
#[test]
fn a_reflexive_ability_reads_a_value_of_the_discarded_cards() {
    assert_node(
        "Enchantment Creature — Manticore",
        "At the beginning of combat on your turn, you may discard a card. When you do, this \
         creature deals X damage to any target, where X is the number of card types the \
         discarded card has.",
    );
}

/// "Those creatures" are the sources that one observation of a grouped damage
/// watch holds (rule 603.2c).
#[test]
fn a_grouped_damage_trigger_names_its_sources() {
    assert_node(
        "Creature",
        "Whenever one or more creatures you control with flying deal combat damage to a \
         player, put a +1/+1 counter on each of those creatures and draw a card.",
    );
}

/// What the controller takes as the permanent enters is chosen then and moved
/// before it (rules 614.1c and 614.13).
#[test]
fn a_permanent_takes_objects_as_it_enters() {
    for text in [
        "As this creature enters, sacrifice any number of permanents. This creature enters with \
         that many +1/+1 counters on it.",
        "As this creature enters, you may sacrifice any number of creatures and/or \
         planeswalkers. If you do, it enters with twice that many +1/+1 counters on it.",
        "As this creature enters, exile any number of creature cards from your graveyard.",
        "As this creature enters, exile an instant or sorcery card from your graveyard.",
    ] {
        assert_node("Creature", text);
    }
}

/// A filter or a number that no choice holds is still refused.
#[test]
fn an_unknown_choice_of_an_entry_is_refused() {
    for text in [
        "As this creature enters, sacrifice any number of artifacts. This creature enters with \
         that many +1/+1 counters on it.",
        "As this creature enters, exile any number of land cards from your graveyard.",
        "As this creature enters, exile two creature cards from your graveyard.",
    ] {
        assert_refused(
            "Creature",
            text,
            "no entry program that runs an operation and reads its result",
        );
    }
}
