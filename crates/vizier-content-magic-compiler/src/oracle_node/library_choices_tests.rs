//! Cards that one instruction looks at or reveals and later ones place.
use super::CompilePath;
use super::tests::probe_source;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, ObjectPredicate, Operation, Program, ProposalKind, Register, SelectionSetTest,
    SelectorKind, choice_prefix,
};

use super::context::Lowering;
use crate::gather::Gather as _;

const MULCH: &str = "Reveal the top four cards of your library. Put all land cards revealed this way into your hand and the rest into your graveyard.";

/// The program of a one-ability card, checked with its catalog.
fn program(type_line: &str, oracle_text: &str) -> Program {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, oracle_text);
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let program = card.abilities[0].program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    program
}

fn reveals(program: &Program) -> usize {
    program
        .operations
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Reveal,
                    ..
                }
            )
        })
        .count()
}

#[test]
fn revealed_cards_are_one_set_that_later_moves_read() {
    let program = program("Sorcery", MULCH);
    assert_eq!(reveals(&program), 1);
    assert!(!choice_prefix::staged_sequence(&program));
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::SelectMatching {
            predicate: ObjectPredicate::Not(inner),
            ..
        } if matches!(inner.as_ref(), ObjectPredicate::InSet { .. })
    )));
}

/// A card of a set that can be an Aura takes its host as it enters (rule
/// 303.4f).
#[test]
fn a_revealed_card_can_enter_from_the_library() {
    program(
        "Enchantment",
        "{2}{G}{G}: Reveal the top card of your library. If it's a creature card, put it onto the battlefield. Otherwise, put it into your graveyard.",
    );
}

#[test]
fn the_rest_of_a_reveal_goes_to_the_bottom_in_a_random_order() {
    let program = program(
        "Creature — Goblin",
        "When this creature enters, reveal the top six cards of your library. Put all Goblin creature cards with mana value 5 or less from among them onto the battlefield and the rest on the bottom of your library in a random order.",
    );
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ReorderLibraryObjects,
            inputs,
            ..
        } if inputs.len() == 4
    )));
}

/// The player orders the cards that stayed in the library after the move
/// (rules 401.4 and 608.2c). The pause after the move can be rebuilt.
#[test]
fn an_order_after_a_move_offers_the_cards_that_stayed() {
    let program = program(
        "Creature — Goblin",
        "When this creature enters, reveal the top four cards of your library. Put all Goblin cards revealed this way into your hand and the rest on the bottom of your library in any order.",
    );
    assert_eq!(private_choices(&program), 1);
    assert!(choice_prefix::staged_sequence(&program));
    let candidates = program.operations.iter().find_map(|operation| {
        if let Operation::ApplyAction {
            kind: ActionKind::BindLibrarySelection,
            inputs,
            ..
        } = operation
        {
            inputs.get(1).copied()
        } else {
            None
        }
    });
    assert!(candidates.is_some());
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetInRegion,
            ..
        } if Some(*out) == candidates
    )));
}

fn private_choices(program: &Program) -> usize {
    program
        .operations
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::BindLibrarySelection,
                    ..
                }
            )
        })
        .count()
}

#[test]
fn a_choice_among_revealed_cards_waits_once() {
    let program = program(
        "Creature — Satyr",
        "When this creature enters, reveal the top four cards of your library. You may put a land card from among them into your hand. Put the rest into your graveyard.",
    );
    assert_eq!(private_choices(&program), 1);
    assert!(choice_prefix::staged_sequence(&program));
}

#[test]
fn a_look_in_a_spell_is_not_tied_to_the_fixed_continuation() {
    let program = program(
        "Sorcery",
        "Look at the top four cards of your library. Put two of them into your hand and the rest into your graveyard. You lose 2 life.",
    );
    assert_eq!(private_choices(&program), 1);
    assert!(choice_prefix::staged_sequence(&program));
}

#[test]
fn one_card_for_each_description_is_a_test_of_the_answer() {
    let program = program(
        "Sorcery",
        "Reveal the top four cards of your library. You may put a creature card and/or a land card from among them into your hand. Put the rest into your graveyard.",
    );
    let selections: Vec<&[Register]> = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                inputs,
                ..
            } = operation
            {
                Some(inputs.as_slice())
            } else {
                None
            }
        })
        .gather();
    // The chooser, the candidates, the count, whether it is required, the
    // test, its bound and one group for each description.
    let [[_, _, _, required, test, _, creatures, lands]] = selections.as_slice() else {
        panic!("{program:?}");
    };
    assert_ne!(creatures, lands);
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ConstBool { out, value: false } if out == required
    )));
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ConstInt { out, value }
            if out == test && *value == SelectionSetTest::OneForEach.code()
    )));
    // One answer has one test of the whole set.
    let two = [
        ir::SelectionConstraint::OneForEach(vec![ir::ObjectFilter::Any]),
        ir::SelectionConstraint::DifferentControllers,
    ];
    assert!(super::choose_domain::constraints(&mut Lowering::default(), &two).is_err());
}

#[test]
fn cards_at_random_are_one_draw_and_no_player_choice() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Return two cards at random from your graveyard to your hand.",
        ),
        (
            "Creature — Zombie",
            "When this creature enters, return a Zombie card at random from your graveyard to your hand.",
        ),
    ] {
        let program = program(type_line, text);
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                inputs,
                ..
            } if inputs.len() == 5
        )));
        assert!(choice_prefix::staged_sequence(&program), "{text}");
    }
}

#[test]
fn a_search_reads_the_one_object_predicate() {
    for text in [
        "Search your library for a Dragon creature card, reveal it, put it into your hand, then shuffle.",
        "Search your library for a blue instant card, reveal that card, put it into your hand, then shuffle.",
        "Search your library for a basic land card or Gate card, reveal it, put it into your hand, then shuffle.",
    ] {
        let program = program("Sorcery", text);
        assert_eq!(private_choices(&program), 1, "{text}");
        assert_eq!(reveals(&program), 1, "{text}");
        assert!(choice_prefix::staged_sequence(&program), "{text}");
    }
}

#[test]
fn a_searched_card_goes_on_top_after_the_shuffle() {
    let program = program(
        "Creature — Gnome",
        "When this creature enters, you may search your library for a basic land card or Cave card, reveal it, then shuffle and put that card on top.",
    );
    // The answer comes first. The search, the reveal and the placement run
    // only if it is yes.
    let Some(Operation::If {
        then_operations,
        else_operations,
        ..
    }) = program
        .operations
        .iter()
        .find(|operation| matches!(operation, Operation::If { .. }))
    else {
        panic!("{program:?}");
    };
    assert!(else_operations.is_empty());
    let searched = Program {
        operations: then_operations.clone(),
        ..program.clone()
    };
    assert_eq!(private_choices(&searched), 1);
    assert_eq!(reveals(&searched), 1);
    assert!(choice_prefix::staged_sequence(&program));
}
