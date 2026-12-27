//! Readings of Oracle Grammar 0.33.0: moves, payments and offers.

use super::CompilePath;

fn compile(type_line: &str, text: &str) -> Result<(), String> {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000057",
        "name":"Node Probe","layout":"normal","mana_cost":"{2}",
        "type_line":type_line,"oracle_text":text
    }))
    .expect("card source");
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    result.map(drop).map_err(|refused| format!("{refused:?}"))
}

#[test]
fn the_controller_of_a_target_may_sacrifice_it() {
    let text = "Whenever this creature attacks, choose up to one target nonland permanent. \
                Its controller may sacrifice it. If they don't, this creature deals 5 damage \
                to that player.";
    assert_eq!(compile("Creature", text), Ok(()));
}

#[test]
fn a_sacrificed_creature_bounds_the_target_of_a_once_each_turn_return() {
    let text = "Whenever you sacrifice a creature, you may return target creature card with \
                lesser mana value from your graveyard to the battlefield tapped. Do this only \
                once each turn.";
    assert_eq!(compile("Enchantment", text), Ok(()));
}

#[test]
fn a_countered_card_can_be_cast_as_the_counter_resolves() {
    let text = "When this creature enters, if you cast it, counter target spell. If that spell \
                is countered this way, exile it instead of putting it into its owner's \
                graveyard, then you may cast it without paying its mana cost.";
    assert_eq!(compile("Creature — Dragon", text), Ok(()));
}

#[test]
fn the_other_target_of_a_pair_is_one_object_after_the_first_left() {
    let text = "Choose up to two target creature cards in your graveyard. An opponent chooses \
                one of them. Return that card to your hand. Return the other to the \
                battlefield under your control. It gains haste. Exile it at the beginning of \
                the next end step.";
    assert_eq!(compile("Sorcery", text), Ok(()));
}

#[test]
fn the_next_spell_from_the_hand_returns_to_it() {
    let text = "{2}: The next time you cast an instant or sorcery spell from your hand this \
                turn, put that card into your hand instead of into your graveyard as it \
                resolves.";
    assert_eq!(compile("Creature", text), Ok(()));
}

#[test]
fn a_spell_gains_a_counter_and_an_ability_as_its_mana_is_spent() {
    let text = "{T}: Add {G}. When you spend this mana to cast a Dragon creature spell, it \
                enters with an additional +1/+1 counter on it and gains hexproof until your \
                next turn.";
    assert_eq!(compile("Artifact", text), Ok(()));
}
