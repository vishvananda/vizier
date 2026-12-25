//! Conditions on a chosen set and the choices that read them.
use vizier_rules::{ActionKind, Operation, SelectionSetTest, ValueType};

use super::CompilePath;

fn compile(type_line: &str, text: &str) -> (CompilePath, Result<crate::CompiledCard, String>) {
    let mut source = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000009342", "name":"Set Keeper",
        "layout":"normal", "mana_cost":"{G}", "type_line":type_line, "oracle_text":text
    });
    if type_line.contains("Creature") {
        source["power"] = "1".into();
        source["toughness"] = "1".into();
    }
    let source: crate::CardSource = serde_json::from_value(source).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    (path, result.map_err(|error| format!("{error:?}")))
}

/// The test codes of the library choices of the card.
fn tests_of(card: &crate::CompiledCard) -> Vec<i64> {
    fn walk(operations: &[Operation], constants: &mut Vec<(u16, i64)>, found: &mut Vec<i64>) {
        for operation in operations {
            if let Operation::ConstInt { out, value } = operation {
                constants.push((out.index, *value));
            }
            if let Operation::ApplyAction {
                kind: ActionKind::BindLibrarySelection,
                inputs,
                ..
            } = operation
                && let Some(code) = inputs.get(6)
                && code.value_type == ValueType::Int
            {
                found.extend(
                    constants
                        .iter()
                        .rev()
                        .find(|(register, _)| *register == code.index)
                        .map(|(_, value)| *value),
                );
            }
            for block in vizier_rules::register_flow::blocks(operation) {
                walk(block, constants, found);
            }
        }
    }
    let mut found = Vec::new();
    for ability in &card.abilities {
        walk(&ability.program.operations, &mut Vec::new(), &mut found);
    }
    found
}

#[test]
fn a_search_states_the_condition_on_its_answer() {
    for (text, test) in [
        (
            "Search your library for up to four Goblin cards with different names, \
             put them onto the battlefield, then shuffle.",
            SelectionSetTest::DifferentNames,
        ),
        (
            "Search your library for any number of creature cards with total mana value 6 \
             or less, put them onto the battlefield, then shuffle.",
            SelectionSetTest::TotalAtMost(vizier_rules::ObjectNumber::ManaValue),
        ),
        (
            "Search your library for a land card of each basic land type, put those cards \
             onto the battlefield, then shuffle.",
            SelectionSetTest::OneForEach,
        ),
    ] {
        let (path, card) = compile("Sorcery", text);
        assert_eq!(path, CompilePath::Node, "{text}");
        let card = card.unwrap_or_else(|error| panic!("{text}: {error}"));
        assert_eq!(tests_of(&card), vec![test.code()], "{text}");
    }
}

#[test]
fn a_condition_that_no_test_states_still_refuses() {
    for text in [
        "Search your library for up to two basic land cards that share a land type, put \
         them onto the battlefield tapped, then shuffle.",
        "For each creature you control, you may search your library for a creature card \
         with the same name as that creature. Put those cards onto the battlefield, then \
         shuffle.",
    ] {
        let error = compile("Sorcery", text).1.expect_err(text);
        assert!(
            error.contains("constraint on a chosen set"),
            "{text}: {error}"
        );
    }
}

/// A choice among the cards at the top of a library stays the private library
/// selection when it has no condition.
#[test]
fn a_choice_among_seen_library_cards_is_a_library_selection() {
    for (type_line, text) in [
        (
            "Instant",
            "Look at the top four cards of your library. Put two of them into your hand and the \
             rest into your graveyard. You lose 2 life.",
        ),
        (
            "Enchantment",
            "If you would draw a card, instead look at the top three cards of your library, then \
             put one of those cards into your hand and the rest on the bottom of your library in \
             any order.",
        ),
    ] {
        let (_, card) = compile(type_line, text);
        let card = card.unwrap_or_else(|error| panic!("{text}: {error}"));
        let programs = format!("{card:?}");
        assert!(
            programs.contains("kind: BindLibrarySelection"),
            "{text}: {programs}"
        );
        assert!(
            !programs.contains("kind: ObjectSelection"),
            "{text}: {programs}"
        );
    }
}
