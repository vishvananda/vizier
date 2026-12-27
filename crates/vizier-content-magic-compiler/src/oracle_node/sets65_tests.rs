//! Tests of the number that a text states for the X of an activation.

use crate::oracle_node::tests::probe_source;

fn names_the_exiled_card(text: &str) -> bool {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(&probe_source("Artifact", text), &ruleset)
        .expect("compiles");
    card.abilities
        .iter()
        .find_map(|ability| {
            ability
                .spec
                .activation
                .as_ref()
                .and_then(|activation| activation.variable_mana_cost_value.as_ref())
        })
        .expect("a stated X")
        .of_exiled_card
}

/// With no exiled card "the mana value of that card" is no number, and a sum
/// over the cards in a hand is a number also when it is zero.
#[test]
fn a_stated_x_is_marked_only_where_it_reads_the_exiled_card() {
    assert!(names_the_exiled_card(
        "Imprint — When this artifact enters, you may exile a creature card from your hand.\n\
         {X}, {T}: Create a token that's a copy of the exiled card. X is the mana value of that card."
    ));
    assert!(!names_the_exiled_card(
        "{X}, {T}: Draw a card. X is the number of cards in your hand."
    ));
}

#[test]
fn a_sacrificed_card_returns_transformed_at_a_later_step() {
    let audit = super::tests::audit(
        "Creature — Serpent Egg",
        "When you sacrifice this creature, return it to the battlefield transformed under its owner's control at the beginning of the next end step.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn the_parity_that_the_source_chose_reads_both_ways() {
    let audit = super::tests::audit(
        "Enchantment",
        "As this enchantment enters, choose odd or even. (Zero is even.)\n\
         Each creature with mana value of the chosen quality has haste.\n\
         Each creature without mana value of the chosen quality enters tapped.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn an_exit_of_the_spell_follows_both_casting_arms() {
    let audit = super::tests::audit(
        "Sorcery",
        "Kicker {2}{W}\n\
         Draw a card. If this spell was kicked, you gain 2 life.\n\
         Exile Node Probe.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}

#[test]
fn the_life_gained_is_read_after_a_move_of_cards() {
    let audit = super::tests::audit(
        "Legendary Creature \u{2014} Giant Warrior",
        "At the beginning of your end step, if you gained life this turn, exile cards from \
         the top of your library until you exile a nonland card. You may cast that card \
         without paying its mana cost if the spell's mana value is less than or equal to \
         the amount of life you gained this turn. Otherwise, put it into your hand.",
    );
    assert!(audit.iter().all(|ability| ability.refusals.is_empty()));
}
