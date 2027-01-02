//! A spell that is exiled as it resolves, and the mana spent on a target
//! spell (rules 601.2h, 607.2a and 614.6).

use super::tests::probe_source;
use crate::oracle_node::CompilePath;

fn admitted(type_line: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        super::tests::audit(type_line, text)
    );
    card.unwrap_or_else(|error| panic!("{text}: {error:?}"));
}

#[test]
fn a_cast_spell_can_be_exiled_as_it_resolves() {
    admitted(
        "Artifact",
        "Whenever a player casts an instant or sorcery spell from their hand, exile it instead of \
         putting it into a graveyard as it resolves.",
    );
}

#[test]
fn the_mana_spent_on_a_target_spell_is_read() {
    admitted(
        "Instant",
        "Counter target spell if no mana was spent to cast it.",
    );
    admitted(
        "Instant",
        "Counter target spell. If the amount of mana spent to cast that spell was less than its \
         mana value, you draw a card.",
    );
}

#[test]
fn a_delayed_trigger_keeps_the_mana_spent_on_a_countered_spell() {
    admitted(
        "Instant",
        "Counter target spell. If you control a Wizard, add an amount of {C} equal to the amount \
         of mana spent to cast that spell at the beginning of your next main phase.",
    );
}

#[test]
fn each_creature_can_damage_its_controller() {
    admitted("Instant", "Each creature deals 1 damage to its controller.");
}

#[test]
fn a_villainous_choice_can_have_two_clauses_in_one_option() {
    admitted(
        "Artifact",
        "Whenever this artifact deals combat damage to a player, that player faces a villainous \
         choice — They sacrifice a nontoken creature of their choice, or they lose 2 life and you \
         draw two cards.",
    );
}

#[test]
fn permanents_that_were_only_damaged_since_they_were_named_deal_damage() {
    admitted(
        "Sorcery",
        "Target creature an opponent controls deals damage equal to its power to each other \
         creature that player controls, then each of those creatures deals damage equal to its \
         power to that creature.",
    );
}

#[test]
fn a_created_token_can_deal_the_named_amount() {
    admitted(
        "Enchantment — Saga",
        "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\n\
         I, II — This Saga deals 2 damage to each opponent and you gain 2 life.\n\
         III — Create an X/X black Nightmare Horror creature token, where X is half your life \
         total, rounded up. It deals X damage to you.",
    );
}

#[test]
fn a_cast_spell_can_gain_rebound() {
    admitted(
        "Legendary Creature — Human Monk",
        "Whenever you cast an instant or sorcery spell from your hand, if this creature attacked \
         this turn, that spell gains rebound.",
    );
}
