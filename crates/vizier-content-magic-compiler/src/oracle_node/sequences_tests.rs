//! A pause after a completed effect keeps each value that the state no longer
//! gives, such as the cards that were revealed before some of them moved
//! (rules 608.2c and 608.2h).
use crate::gather::Gather as _;
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};
use vizier_rules::{ActionKind, Operation, Program, ValueType, choice_prefix};

fn source(type_line: &str, oracle_text: &str) -> CardSource {
    let creature = type_line.contains("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f105",
        "name": "Sequence Probe", "layout": "normal", "mana_cost": "{1}",
        "type_line": type_line, "oracle_text": oracle_text, "keywords": [],
        "power": creature.then_some("1"), "toughness": creature.then_some("1")
    }))
    .unwrap()
}

/// The program of the card's one ability, from a catalog that validates.
fn program(type_line: &str, text: &str) -> Program {
    let rules = default_ruleset().unwrap();
    let card = OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source(type_line, text), &rules)
        .unwrap_or_else(|coverage| panic!("{text}: {coverage:?}"));
    let program = card.abilities[0].program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    program
}

/// The types of the values that the record keeps at each pause.
fn kept(program: &Program) -> Vec<Vec<ValueType>> {
    choice_prefix::waiting_positions(program)
        .unwrap()
        .iter()
        .map(|position| {
            choice_prefix::staged_choice(program, position)
                .unwrap()
                .kept
                .iter()
                .map(|register| register.value_type)
                .collect()
        })
        .collect()
}

/// The revealed cards are read before the Goblins leave the library, so the
/// order of the rest takes them from the record.
#[test]
fn the_order_after_a_move_keeps_the_revealed_cards() {
    let program = program(
        "Creature — Goblin",
        "When this creature enters, reveal the top four cards of your library. Put all Goblin cards revealed this way into your hand and the rest on the bottom of your library in any order.",
    );
    assert!(choice_prefix::staged_sequence(&program), "{program:?}");
    assert!(
        kept(&program)
            .iter()
            .flatten()
            .any(|value_type| *value_type == ValueType::ObjectSet),
        "{program:?}"
    );
}

/// The number of discarded cards is a record of the discard, and the draw that
/// follows it can wait for a replacement (rule 616.1).
#[test]
fn a_draw_after_a_discard_keeps_its_number() {
    let program = program(
        "Sorcery",
        "Target player discards two cards, then draws as many cards as they discarded this way.",
    );
    assert!(choice_prefix::staged_sequence(&program), "{program:?}");
}

/// Manifest dread after an effect is a private look and one selection, which
/// the instruction cursor rebuilds (rule 701.62a). Another player can make the
/// choice, and several of them each look and choose for themselves.
#[test]
fn manifest_dread_after_a_return_is_staged() {
    for (text, times) in [
        (
            "Return up to one target nonland permanent to its owner's hand. Manifest dread.",
            1,
        ),
        (
            "Return target creature to its owner's hand. Its controller manifests dread.",
            1,
        ),
        ("Manifest dread twice.", 2),
    ] {
        let program = program("Instant", text);
        assert!(choice_prefix::staged_sequence(&program), "{program:?}");
        let applied: Vec<ActionKind> = program
            .operations
            .iter()
            .filter_map(|operation| {
                if let Operation::ApplyAction { kind, .. } = operation {
                    Some(*kind)
                } else {
                    None
                }
            })
            .gather();
        for expected in [ActionKind::BindLibrarySelection, ActionKind::ManifestCards] {
            let found = applied.iter().filter(|kind| **kind == expected).count();
            assert_eq!(found, times, "{text}: {applied:?}");
        }
        assert!(!applied.contains(&ActionKind::ManifestFromInspectedLibraryTop));
    }
}
