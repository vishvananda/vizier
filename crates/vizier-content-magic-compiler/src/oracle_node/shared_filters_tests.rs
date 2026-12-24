//! Sacrifice choices and damage sources that read the shared object predicate,
//! and the near misses that stay refused.

use super::CompilePath;
use super::tests::probe_source;
use vizier_rules::choice_prefix::staged_sequence;
use vizier_rules::{ActionKind, ObjectPredicate, Operation, Program};

fn card_source(type_line: &str, text: &str) -> crate::CardSource {
    let mut source = probe_source(type_line, text);
    if type_line.contains("Creature") {
        source.power = Some("2".to_owned());
        source.toughness = Some("2".to_owned());
    }
    source
}

fn programs(type_line: &str, text: &str) -> Vec<Program> {
    let source = card_source(type_line, text);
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
    let programs = card
        .abilities
        .iter()
        .map(|ability| ability.program.clone())
        .collect();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    programs
}

fn refused(type_line: &str, text: &str) {
    let source = card_source(type_line, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (_, card) = compiler.compile_with_path(&source, &rules);
    assert!(card.is_err(), "{text}");
}

/// Whether the program, or one of its blocks, has a wanted operation.
fn has(operations: &[Operation], wanted: &impl Fn(&Operation) -> bool) -> bool {
    operations.iter().any(|operation| {
        wanted(operation)
            || vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .any(|block| has(block, wanted))
    })
}

fn applies(program: &Program, expected: ActionKind) -> bool {
    has(
        &program.operations,
        &|operation| matches!(operation, Operation::ApplyAction { kind, .. } if *kind == expected),
    )
}

/// Whether the program keeps only the permanents of one player.
fn keeps_one_controller(program: &Program) -> bool {
    has(&program.operations, &|operation| {
        matches!(operation, Operation::SelectMatching { predicate, .. }
            if *predicate == ObjectPredicate::ControlledBy(0))
    })
}

#[test]
fn a_sacrifice_choice_reads_the_shared_predicate() {
    for (type_line, text, one_player) in [
        (
            "Sorcery",
            "Each opponent sacrifices a nontoken creature of their choice.",
            false,
        ),
        (
            "Creature — Vampire",
            "At the beginning of your upkeep, each player sacrifices a non-Vampire creature of their choice.",
            false,
        ),
        (
            "Creature — Demon",
            "At the beginning of your upkeep, sacrifice a creature other than this creature.",
            true,
        ),
        (
            "Instant",
            "Target player sacrifices two attacking creatures of their choice.",
            true,
        ),
        (
            "Instant",
            "Draw a card. Target player sacrifices an attacking creature of their choice.",
            true,
        ),
        (
            "Instant",
            "Sacrifice a creature or land. Draw a card.",
            true,
        ),
    ] {
        let programs = programs(type_line, text);
        let [program] = programs.as_slice() else {
            panic!("{text}: {programs:?}");
        };
        assert!(
            applies(program, ActionKind::PlayersObjectSelection)
                && applies(program, ActionKind::BatchSacrifice)
                && !applies(program, ActionKind::SimultaneousSacrifice),
            "{text}: {program:?}"
        );
        assert_eq!(keeps_one_controller(program), one_player, "{text}");
        assert!(staged_sequence(program), "{text}: {program:?}");
    }
}

#[test]
fn a_closed_domain_keeps_its_sacrifice_program() {
    let text = "Each opponent sacrifices a creature of their choice.";
    let programs = programs("Sorcery", text);
    let [program] = programs.as_slice() else {
        panic!("{programs:?}");
    };
    assert!(applies(program, ActionKind::SimultaneousSacrifice));
    assert!(!applies(program, ActionKind::PlayersObjectSelection));
}

#[test]
fn sacrifice_choices_without_a_recipient_stay_refused() {
    for text in [
        // The spell has no X.
        "Each player sacrifices X nontoken creatures of their choice.",
        // One resolution has one choice by several players.
        "Each opponent sacrifices a nontoken enchantment of their choice, then sacrifices a nontoken creature of their choice.",
        // Each player's own greatest power is no single number.
        "Each opponent sacrifices a creature of their choice with the greatest power among creatures they control.",
    ] {
        refused("Sorcery", text);
    }
}

fn captures_a_dealer(program: &Program) -> bool {
    program
        .captures
        .iter()
        .any(|capture| capture.tag == vizier_rules::DAMAGE_SOURCE_CAPTURE)
}

#[test]
fn the_event_object_deals_the_damage() {
    for text in [
        "Whenever another creature you control enters, it deals damage equal to its power to any target.",
        "Whenever another creature you control enters, it deals damage equal to its power to each opponent.",
        "Whenever another creature you control dies, it deals damage equal to its power to target player or planeswalker.",
    ] {
        let programs = programs("Enchantment", text);
        let [program] = programs.as_slice() else {
            panic!("{text}: {programs:?}");
        };
        assert!(captures_a_dealer(program), "{text}: {program:?}");
    }
}

#[test]
fn a_source_that_the_event_names_needs_no_capture() {
    let text = "Cycling {2}{R}\nWhen you cycle this card, it deals 1 damage to any target.";
    let programs = programs("Creature — Lizard", text);
    assert!(!programs.iter().any(captures_a_dealer), "{programs:?}");
}

#[test]
fn an_earlier_instruction_supplies_the_dealer() {
    for text in [
        // The chosen creature (rule 608.2d).
        "Choose a Giant creature you control. It deals damage equal to its power to target creature.",
        // The permanent that the instruction put onto the battlefield.
        "Put target creature card from a graveyard onto the battlefield under your control. That creature deals damage equal to its power to each other creature.",
    ] {
        programs("Sorcery", text);
    }
}

#[test]
fn a_dealer_without_a_binding_stays_refused() {
    // The chosen card stays in the graveyard. The result of its choice does
    // not name it (rule 400.7).
    refused(
        "Sorcery",
        "Choose a creature card in your graveyard. It deals damage equal to its power to target creature.",
    );
}
