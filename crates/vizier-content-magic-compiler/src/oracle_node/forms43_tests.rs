//! Specialize and the event of a card that specializes.

use vizier_rules::{ActionKind, Operation};

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let input = super::tests::probe_source(type_line, text);
    let (_, card) = grammar.compile_with_path(&input, &rules);
    card.map_err(|error| format!("{error:?}"))
}

#[test]
fn specialize_is_one_sorcery_activation_for_each_color() {
    let card = compile("Legendary Creature — Goblin", "Specialize {2}").unwrap();
    assert_eq!(card.abilities.len(), 5);
    for ability in &card.abilities {
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::Specialize,
                ..
            }
        )));
    }
}

#[test]
fn the_new_version_observes_its_own_specialization() {
    for text in [
        "When this creature specializes, draw a card.",
        "When this creature enters or specializes, draw a card.",
        "Whenever this creature specializes or attacks, draw a card.",
    ] {
        let card = compile("Legendary Creature — Goblin", text);
        assert!(card.is_ok(), "{text}: {card:?}");
    }
}

#[test]
fn unread_parts_of_specialize_are_refused() {
    for (text, gap) in [
        ("Specialize {X}", "specialize variable cost"),
        (
            "Specialize {2}. Activate only if a player has 13 or less life.",
            "keyword with an added condition",
        ),
        (
            "Whenever a creature you control specializes, draw a card.",
            "Engine(\"specialize\")",
        ),
    ] {
        let audits = super::tests::audit("Legendary Creature — Goblin", text);
        assert!(format!("{audits:?}").contains(gap), "{text}: {audits:?}");
    }
}

#[test]
fn a_card_that_can_specialize_needs_its_versions() {
    let card = compile("Legendary Creature — Goblin", "Specialize {2}").unwrap();
    let rules = crate::default_ruleset().unwrap();
    let cards = vec![card];
    let linked = crate::ruleset_for_cards(&rules, &cards).unwrap();
    assert_eq!(
        crate::build_catalog(cards, &linked).err(),
        Some(crate::CatalogError::IncompleteSpecializeFamily)
    );
}

#[test]
fn an_attraction_is_opened_by_one_action_with_its_number() {
    for text in ["Open an Attraction.", "Open two Attractions."] {
        let card = compile("Sorcery", text).unwrap();
        assert!(
            card.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::OpenAttraction,
                        ..
                    }
                )),
            "{text}"
        );
    }
}

#[test]
fn a_visit_without_lit_numbers_and_unread_attraction_acts_are_refused() {
    for (type_line, text, gap) in [
        (
            "Artifact — Attraction",
            "Visit — Draw a card.",
            "engine:attraction",
        ),
        (
            "Sorcery",
            "Roll to visit your Attractions.",
            "no roll to visit as an instruction",
        ),
    ] {
        let result = compile(type_line, text);
        let audits = super::tests::audit(type_line, text);
        assert!(
            format!("{result:?}{audits:?}").contains(gap),
            "{type_line}: {result:?} {audits:?}"
        );
    }
}
