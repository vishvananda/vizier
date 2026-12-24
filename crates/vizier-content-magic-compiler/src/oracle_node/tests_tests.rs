//! Tests that a text can make on an object or on the game, at each place that
//! can hold one (rules 602.5b, 603.4 and 608.2h).
use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;

use super::CompilePath;
use super::tests::{audit, probe_source};

fn compiled(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    if path != CompilePath::Node {
        return Err(format!("{path:?}: {result:?}"));
    }
    let card = result.map_err(|error| format!("{error:?}"))?;
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked)
        .map_err(|error| format!("{error:?}"))?;
    Ok(card)
}

fn assert_lowers(type_line: &str, text: &str) {
    if let Err(error) = compiled(type_line, text) {
        panic!("refused: {text}: {error}");
    }
}

fn assert_refuses(type_line: &str, text: &str, reason: &str) {
    let found: Vec<String> = audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather();
    assert!(
        found.iter().any(|refusal| refusal.contains(reason)),
        "{text}: {found:?}"
    );
}

#[test]
fn one_trigger_for_several_attackers_tests_its_source_twice() {
    assert_lowers(
        "Creature — Human Rebel",
        "Whenever one or more creatures attack you, if this creature is untapped, you may untap all creatures you control.",
    );
    // A departed source is read with what was attached to it (rule 603.10a).
    assert_lowers(
        "Creature — Human Rebel",
        "Whenever one or more creatures attack you, if this creature is equipped, draw a card.",
    );
}

#[test]
fn an_activation_condition_reads_the_source_as_it_is() {
    for (type_line, text) in [
        (
            "Land",
            "{T}: Add {G}. Activate only if this land entered this turn.",
        ),
        (
            "Creature — Salamander",
            "{R}: This creature gets +1/+0 until end of turn. Activate only if this creature is blocked.",
        ),
    ] {
        assert_lowers(type_line, text);
    }
    // No player may look at the card to decide whether to activate.
    assert!(
        compiled(
            "Artifact",
            "{1}: Draw a card. Activate only if the top card of your library is a creature card.",
        )
        .is_err()
    );
}

#[test]
fn the_time_of_an_entry_outlasts_the_permanent() {
    assert_lowers(
        "Creature — Plant",
        "At the beginning of your end step, if this creature didn't enter the battlefield this turn, return it to its owner's hand.",
    );
    assert_lowers(
        "Creature — Soldier",
        "At the beginning of your end step, if this creature is equipped, draw a card.",
    );
}

#[test]
fn a_target_is_tested_where_it_was_chosen() {
    assert_lowers(
        "Instant",
        "Counter target spell if it shares a color with a creature you control.",
    );
}

#[test]
fn the_card_that_a_move_exiled_is_tested_in_exile() {
    assert_lowers(
        "Creature — Salamander",
        "{T}: Exile the top card of target player's library. If it's a land card, you gain 1 life.",
    );
}

#[test]
fn a_prevention_effect_moves_no_tested_object() {
    assert_lowers(
        "Instant",
        "Prevent all damage target attacking or blocking creature would deal this turn. If that creature is black or red, destroy it.",
    );
}

#[test]
fn a_fact_that_an_earlier_instruction_changed_is_read_at_its_instruction() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Discard your hand, then draw a card for each card you've discarded this turn.",
        ),
        (
            "Instant",
            "Return target creature to its owner's hand. If you've discarded a card this turn, draw a card.",
        ),
    ] {
        let card =
            compiled(type_line, text).unwrap_or_else(|error| panic!("refused: {text}: {error}"));
        assert!(
            card.abilities.iter().any(|ability| {
                vizier_rules::choice_prefix::reads_fact_after_change(&ability.program)
            }),
            "{text}"
        );
    }
    // A mana ability has no instruction to read at: its program is evaluated
    // once (rule 605.3b). A cost that only taps and the added mana change no
    // fact, so that one reading is the reading of the instruction.
    let card = compiled(
        "Land",
        "{T}: Add {C}. You gain life equal to the number of cards you've discarded this turn.",
    )
    .unwrap();
    let linked = crate::ruleset_for_cards(
        &crate::default_ruleset().unwrap(),
        std::slice::from_ref(&card),
    )
    .unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert!(
        catalog.abilities[0]
            .activation
            .as_ref()
            .unwrap()
            .is_mana_ability
    );
    // A cost that changes the fact would make the one reading stale.
    assert_refuses(
        "Land",
        "{T}, Discard a card: Add {C}. You gain life equal to the number of cards you've discarded this turn.",
        "object test after an effect of a mana ability",
    );
}

#[test]
fn a_departed_source_keeps_its_numbers() {
    assert_lowers(
        "Creature — Human Berserker",
        "When this creature dies, if its power was 3 or greater, create a 2/2 black Zombie Berserker creature token.",
    );
}

#[test]
fn the_top_card_is_tested_before_any_instruction_changes_it() {
    assert_lowers(
        "Creature — Weird",
        "Whenever this creature deals combat damage to a player, put a +1/+1 counter on this creature if the top card of your library is a nonland card. Otherwise, you may mill a card.",
    );
}

#[test]
fn a_list_of_numbers_is_one_comparison_for_each_number() {
    let equal = |value| ir::NumberTest::Compare {
        comparison: ir::Comparison::Equal,
        value: ir::Expr::Constant(value),
    };
    let listed = ir::Condition::Compare {
        left: ir::Expr::TurnNumber,
        test: ir::NumberTest::AnyOf(vec![equal(1), equal(2), equal(3)]),
    };
    let Some(ir::Condition::AnyOf(parts)) = super::condition_leaf::normalized(&listed) else {
        panic!("not split");
    };
    assert_eq!(parts.len(), 3);
    let empty = ir::Condition::Compare {
        left: ir::Expr::TurnNumber,
        test: ir::NumberTest::AnyOf(Vec::new()),
    };
    assert!(super::condition_leaf::normalized(&empty).is_none());
}
