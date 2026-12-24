//! Entry choices of an anchor word or of a player (CR 607.2d).

use super::CompilePath;
use super::tests::probe_source;
use vizier_rules::{Operation, Program, QueryKind};

fn compiled(type_line: &str, text: &str) -> crate::DefinitionCatalog {
    let source = probe_source(type_line, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap_or_else(|error| {
        panic!("{text}: {error:?} {:?}", compiler.audit_nodes(&source));
    });
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

fn refused(type_line: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (_, card) = compiler.compile_with_path(&source, &rules);
    assert!(card.is_err(), "{text}");
}

fn asks_for_the_word(program: &Program) -> bool {
    program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ChosenAnchorWord,
                ..
            }
        )
    })
}

#[test]
fn each_bullet_of_an_anchor_word_choice_tests_the_chosen_word() {
    let catalog = compiled(
        "Enchantment",
        "As this enchantment enters, choose Khans or Dragons.\n• Khans — At the beginning of your upkeep, you gain 2 life.\n• Dragons — At the beginning of your upkeep, each opponent loses 2 life.",
    );
    let tests = catalog
        .programs
        .iter()
        .filter(|program| asks_for_the_word(program))
        .count();
    assert!(tests >= 2, "{tests}");
}

#[test]
fn a_word_that_the_entry_choice_does_not_offer_stays_refused() {
    refused(
        "Enchantment",
        "As this enchantment enters, choose Khans or Dragons.\n• Mardu — At the beginning of your upkeep, you gain 2 life.",
    );
}

#[test]
fn a_player_can_be_the_entry_choice() {
    compiled(
        "Artifact Creature — Construct",
        "As this creature enters, choose a player.\nWhenever this creature is dealt damage, it deals that much damage to the chosen player.",
    );
}

#[test]
fn an_entry_library_search_can_have_an_intervening_if() {
    compiled(
        "Creature — Dog",
        "When this creature enters, if an opponent controls more lands than you, search your library for a basic Plains card, put it onto the battlefield tapped, then shuffle.",
    );
}

#[test]
fn a_revealed_hand_loses_every_card_that_the_filter_names() {
    compiled(
        "Sorcery",
        "Target player reveals their hand and discards all Trap cards.",
    );
}
