//! One joint choice by the players of a loop, and the near misses that stay
//! refused.
use super::CompilePath;
use super::tests::{audit, probe_source};
use crate::gather::Gather as _;
use vizier_rules::choice_prefix::staged_sequence;
use vizier_rules::{
    ActionKind, ChoosingPlayers, Operation, Program, ProposalKind, Register, SelectorKind,
};

fn program(text: &str) -> Program {
    let source = probe_source("Sorcery", text);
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

fn constant(program: &Program, register: Register) -> Option<i64> {
    program.operations.iter().find_map(|operation| {
        if let Operation::ConstInt { out, value } = operation
            && *out == register
        {
            Some(*value)
        } else {
            None
        }
    })
}

/// The choosers, the bounds and the hand flag of the only joint choice of the
/// program.
fn choice(program: &Program) -> [Option<i64>; 4] {
    let choices = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ApplyAction {
                kind: ActionKind::PlayersObjectSelection,
                inputs,
                ..
            } = operation
            {
                Some([1, 3, 4, 5].map(|index| constant(program, inputs[index])))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let [choice] = choices.as_slice() else {
        panic!("{program:?}");
    };
    *choice
}

#[test]
fn every_player_chooses_once_before_one_action() {
    let most = i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS);
    for (text, choosers, minimum, maximum, hands) in [
        (
            "Each player puts a creature card from their graveyard onto the battlefield.",
            ChoosingPlayers::All,
            1,
            1,
            0,
        ),
        (
            "Each opponent exiles a card from their hand.",
            ChoosingPlayers::Opponents,
            1,
            1,
            1,
        ),
        (
            "Each other player may return a creature card from their graveyard to the battlefield.",
            ChoosingPlayers::Others,
            0,
            1,
            0,
        ),
        (
            "Each player returns a creature they control to its owner's hand.",
            ChoosingPlayers::All,
            1,
            1,
            0,
        ),
        (
            "Each player may put any number of land cards from their hand onto the battlefield.",
            ChoosingPlayers::All,
            0,
            most,
            1,
        ),
        (
            "Each player chooses three permanents they control, then sacrifices the rest.",
            ChoosingPlayers::All,
            3,
            3,
            0,
        ),
        (
            "Each opponent chooses two cards in their graveyard and exiles the rest.",
            ChoosingPlayers::Opponents,
            2,
            2,
            0,
        ),
        (
            "Each player discards a nonland card.",
            ChoosingPlayers::All,
            1,
            1,
            1,
        ),
        (
            "Each player puts a card from their hand on top of their library.",
            ChoosingPlayers::All,
            1,
            1,
            1,
        ),
        (
            "Each player chooses a creature they control. Destroy the rest.",
            ChoosingPlayers::All,
            1,
            1,
            0,
        ),
        (
            "Each player chooses six lands they control. Destroy all other permanents.",
            ChoosingPlayers::All,
            6,
            6,
            0,
        ),
    ] {
        let program = program(text);
        assert_eq!(
            choice(&program),
            [
                Some(choosers.operand()),
                Some(minimum),
                Some(maximum),
                Some(hands)
            ],
            "{text}: {program:?}"
        );
        assert!(staged_sequence(&program), "{text}: {program:?}");
    }
}

#[test]
fn the_rest_is_sacrificed_by_one_action() {
    let program =
        program("Each player chooses three permanents they control, then sacrifices the rest.");
    let sacrifices = program
        .operations
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::BatchSacrifice,
                    ..
                }
            )
        })
        .count();
    assert_eq!(sacrifices, 1, "{program:?}");
}

#[test]
fn each_chosen_card_is_discarded() {
    let program = program("Each player discards a nonland card.");
    let discards = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ForEach { operations, .. }
                if matches!(
                    operations.as_slice(),
                    [Operation::ProposeEvent {
                        kind: ProposalKind::Discard,
                        ..
                    }]
                )
        )
    });
    assert!(discards, "{program:?}");
}

/// "All other permanents" are the ones that were no candidates and then the
/// candidates that no player chose.
#[test]
fn all_other_permanents_join_the_others_and_the_unchosen() {
    let program =
        program("Each player chooses six lands they control. Destroy all other permanents.");
    let union = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Select {
                selector: SelectorKind::ObjectSetUnion,
                ..
            }
        )
    });
    assert!(union, "{program:?}");
}

/// The engine asks for the object that each Aura of the group enchants
/// (rule 303.4f).
#[test]
fn a_group_entry_that_can_hold_an_aura_lowers() {
    program(
        "Each player may put an artifact, creature, enchantment, or land card from their hand onto the battlefield.",
    );
}

#[test]
fn near_misses_stay_refused_by_name() {
    {
        let (text, expected) = (
            "Each player puts two cards from their hand on top of their library.",
            "library order",
        );
        let refusals = audit("Sorcery", text)
            .iter()
            .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
            .gather::<Vec<_>>();
        assert!(
            refusals.iter().any(|refusal| refusal.contains(expected)),
            "{text}: {refusals:?}"
        );
    }
}
