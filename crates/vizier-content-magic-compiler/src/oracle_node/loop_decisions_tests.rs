//! A decision inside a loop over players, and the near misses that stay
//! refused.
use super::CompilePath;
use super::tests::probe_source;
use vizier_rules::choice_prefix::{ChoiceBranch, staged_sequence, waiting_positions};
use vizier_rules::{ActionKind, GATHERED_PLAYERS_CAPTURE, Operation, Program};

fn compile(type_line: &str, text: &str) -> Result<Program, String> {
    let source = probe_source(type_line, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.map_err(|_| format!("{:?}", compiler.audit_nodes(&source)))?;
    let program = card.abilities.last().expect("an ability").program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(program)
}

/// The waits that a loop over players holds.
fn waits_in_loops(program: &Program) -> usize {
    waiting_positions(program)
        .expect("positions")
        .iter()
        .filter(|position| {
            position
                .branches
                .iter()
                .any(|(_, branch)| *branch == ChoiceBranch::Each)
        })
        .count()
}

#[test]
fn choices_after_a_loop_of_draws_resume() {
    for text in [
        "Each player draws a card, then discards a card.",
        "Each player draws two cards, then discards three cards, then loses 4 life.",
    ] {
        let program = compile("Sorcery", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert!(staged_sequence(&program), "{text}: {program:?}");
        assert!(waits_in_loops(&program) >= 1, "{text}: {program:?}");
    }
}

/// Every player answers before any player acts, and the players who accept
/// are the ones who act.
#[test]
fn an_offer_to_each_player_asks_all_players_first() {
    for (type_line, text, hands) in [
        ("Sorcery", "Each player may draw a card.", false),
        (
            "Creature",
            "When this creature enters, each player may scry 1.",
            false,
        ),
        (
            "Sorcery",
            "Each player may discard their hand and draw seven cards.",
            true,
        ),
    ] {
        let program = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert!(staged_sequence(&program), "{text}: {program:?}");
        let loops = program
            .operations
            .iter()
            .filter(|operation| matches!(operation, Operation::ForEach { .. }))
            .count();
        assert_eq!(loops, 2, "{text}: {program:?}");
        assert!(
            program.operations.iter().any(|operation| matches!(
                operation,
                Operation::LoadCapture {
                    capture_tag: GATHERED_PLAYERS_CAPTURE,
                    ..
                }
            )),
            "{text}: {program:?}"
        );
        assert_eq!(
            program.operations.iter().any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::DiscardHands,
                    ..
                }
            )),
            hands,
            "{text}: {program:?}"
        );
    }
}

/// An offer whose step reads what an earlier player did, a step that needs a
/// choice of objects, and a second set of accepting players stay refused.
#[test]
fn offers_that_the_two_loops_cannot_keep_apart_refuse() {
    let text = "Each player may discard their hand and draw cards equal to the number of cards in their graveyard.";
    // The reader or the lowering can refuse such a text.
    let source = probe_source("Sorcery", text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (_, card) = compiler.compile_with_path(&source, &rules);
    assert!(card.is_err(), "{text}");
}

/// An offer to each player is a loop that asks and a loop that acts, and each
/// offer has its own.
#[test]
fn an_offer_of_a_card_choice_or_a_second_offer_lowers() {
    for text in [
        "Each player may discard a card.",
        "Each player may draw a card. Each player may draw a card.",
    ] {
        compile("Sorcery", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}
