//! A card chosen from a hand or a graveyard while an ability resolves, and the
//! move that reads the choice (rules 608.2c and 608.2d).

use super::CompilePath;
use super::tests::probe_source;
use vizier_rules::choice_prefix::staged_sequence;
use vizier_rules::{ActionKind, Operation, Program};

fn program(type_line: &str, text: &str) -> Program {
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
        .collect::<Vec<_>>();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let [program] = programs.as_slice() else {
        panic!("{text}: {programs:?}");
    };
    program.clone()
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

#[test]
fn a_card_choice_stands_at_each_position() {
    for (type_line, text) in [
        (
            "Creature — Elf",
            "When this creature enters, you may put a land card from your hand onto the battlefield.",
        ),
        (
            "Sorcery",
            "Draw a card. You may put a land card from your hand onto the battlefield.",
        ),
        (
            "Sorcery",
            "Mill three cards, then return a creature card from your graveyard to your hand.",
        ),
        (
            "Sorcery",
            "You gain 2 life. Return a creature card from your graveyard to your hand. Draw a card.",
        ),
        (
            "Sorcery",
            "Return a creature card from your graveyard to the battlefield.",
        ),
        // The entry asks which object an Aura card enchants (rule 303.4f).
        (
            "Sorcery",
            "Return a permanent card with mana value 3 or less from your graveyard to the battlefield.",
        ),
        (
            "Sorcery",
            "Return an enchantment card from your graveyard to the battlefield.",
        ),
        (
            "Instant",
            "Draw two cards, then put a card from your hand on the bottom of your library.",
        ),
        (
            "Creature — Orc",
            "Whenever this creature attacks, you may put a land card from your hand onto the battlefield. If you do, draw a card.",
        ),
    ] {
        let program = program(type_line, text);
        assert!(
            applies(&program.operations, ActionKind::ObjectSelection),
            "{text}: {program:?}"
        );
        assert!(staged_sequence(&program), "{text}: {program:?}");
    }
}
