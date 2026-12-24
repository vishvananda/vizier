//! A sacrifice after other effects, and a discard by the player of a permanent
//! or spell that an earlier effect moved (rules 608.2c, 608.2h, 701.21a).

use super::CompilePath;
use super::tests::probe_source;
use vizier_rules::choice_prefix::staged_sequence;
use vizier_rules::{ActionKind, Operation, Program};

fn programs(type_line: &str, text: &str) -> Vec<Program> {
    let mut source = probe_source(type_line, text);
    if type_line.contains("Creature") {
        source.power = Some("2".to_owned());
        source.toughness = Some("2".to_owned());
    }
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

/// Whether the program applies the action, in the root block or in a branch.
fn applies(operations: &[Operation], expected: ActionKind) -> bool {
    operations.iter().any(|operation| {
        matches!(operation, Operation::ApplyAction { kind, .. } if *kind == expected)
            || vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .any(|block| applies(block, expected))
    })
}

fn assert_staged(type_line: &str, text: &str, expected: ActionKind) {
    let programs = programs(type_line, text);
    let [program] = programs.as_slice() else {
        panic!("{text}: {programs:?}");
    };
    assert!(
        applies(&program.operations, expected),
        "{text}: {program:?}"
    );
    assert!(staged_sequence(program), "{text}: {program:?}");
}

#[test]
fn a_sacrifice_stands_at_each_staged_position() {
    for (type_line, text) in [
        (
            "Instant",
            "Target player sacrifices a creature of their choice and loses 1 life.",
        ),
        ("Instant", "Draw two cards, then sacrifice a permanent."),
        (
            "Sorcery",
            "Draw a card. Each player sacrifices two creatures of their choice.",
        ),
        (
            "Creature — Homunculus",
            "{1}{U}, {T}: Create a 2/2 blue Homunculus creature token, then sacrifice a creature.",
        ),
        (
            "Creature — Horror",
            "When this creature enters, each opponent sacrifices a creature of their choice and loses 3 life.",
        ),
        (
            "Creature — Demon Spirit",
            "At the beginning of your upkeep, sacrifice a creature if you don't control an Ogre.",
        ),
    ] {
        assert_staged(type_line, text, ActionKind::SimultaneousSacrifice);
    }
}

#[test]
fn the_player_of_a_moved_object_discards() {
    for (type_line, text, expected) in [
        (
            "Sorcery",
            "Destroy target creature. Its controller discards a card.",
            ActionKind::DiscardChosen,
        ),
        (
            "Instant",
            "Return target permanent to its owner's hand. Then that player discards a card.",
            ActionKind::DiscardChosen,
        ),
        (
            "Instant",
            "Counter target spell. Its controller discards a card.",
            ActionKind::DiscardChosen,
        ),
        (
            "Sorcery",
            "Node Probe deals 3 damage to target player or planeswalker. That player or that planeswalker's controller discards two cards.",
            ActionKind::TargetHandDiscardByChooser,
        ),
    ] {
        assert_staged(type_line, text, expected);
    }
}

#[test]
fn a_controller_is_read_after_control_changes() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    // "Its controller" is the player as the card is discarded (rule
    // 608.2h).
    let text = "Gain control of target creature until end of turn. Its controller discards a card.";
    let (_, card) = compiler.compile_with_path(&probe_source("Sorcery", text), &rules);
    assert!(card.is_ok(), "{text}: {card:?}");
}
