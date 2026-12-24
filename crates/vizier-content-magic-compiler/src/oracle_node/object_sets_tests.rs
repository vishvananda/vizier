//! One accepted reading for each kind of object set, beside the near miss
//! that stays refused.

use super::tests::{audit, probe_source};
use crate::gather::Gather as _;

fn refusals(type_line: &str, text: &str) -> Vec<super::NodeRefusal> {
    audit(type_line, text)
        .into_iter()
        .flat_map(|ability| ability.refusals)
        .filter(|refusal| refusal.form != "Ability::Enchant")
        .gather()
}

/// The card lowers through the node compiler into a valid catalog.
fn accept(type_line: &str, text: &str) {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile_with_path(&probe_source(type_line, text), &ruleset);
    assert_eq!(path, super::CompilePath::Node, "{text}: {card:?}");
    let card = card.expect("node lowering");
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid catalog");
}

#[test]
fn an_aggregate_reads_the_cards_that_a_move_delivered() {
    accept(
        "Instant",
        "Mill a card, then draw cards equal to the milled card's mana value.",
    );
}

/// The record of a pause at the second choice holds the cards of the first.
#[test]
fn two_card_choices_in_a_row_keep_the_first_cards() {
    accept(
        "Instant",
        "Mill four cards, then return a creature card and a land card from your graveyard to your hand.",
    );
}

#[test]
fn a_variable_discard_counts_what_it_discarded() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let mut source = probe_source(
        "Instant",
        "Draw X cards, then discard X cards. Create a 1/1 white Spirit creature token with flying for each card type among cards discarded this way.",
    );
    source.mana_cost = Some("{X}{U}".into());
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile_with_path(&source, &ruleset);
    assert_eq!(path, super::CompilePath::Node);
    card.expect("node lowering");
}

#[test]
fn a_set_of_your_spells_takes_an_ability() {
    accept("Enchantment", "Creature spells you cast have convoke.");
    // A cascade of the spell is a trigger that the rule links.
    accept("Enchantment", "Creature spells you cast have cascade.");
}

#[test]
fn a_host_of_any_type_loses_its_abilities_but_takes_no_pump() {
    let lost = "Enchant artifact or creature\nEnchanted permanent loses all abilities and doesn't untap during its controller's untap step.";
    let found = refusals("Enchantment — Aura", lost);
    assert!(found.is_empty(), "{found:?}");
    let pumped =
        "Enchant artifact or creature\nEnchanted permanent loses all abilities and gets +2/+2.";
    assert!(!refusals("Enchantment — Aura", pumped).is_empty());
}
