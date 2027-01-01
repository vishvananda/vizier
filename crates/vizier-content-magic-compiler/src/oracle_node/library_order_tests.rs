//! Cards that reach a library together: each owner arranges its own cards
//! (rule 401.4). One accepted form of each destination and the near misses
//! that must still refuse.

use super::tests::audit;
use crate::gather::Gather as _;
use vizier_rules::choice_prefix::staged_sequence;
use vizier_rules::{
    ActionKind, ChoosingPlayers, ObjectSetZoneChangeMode, Operation, Program, Register,
};

fn program(type_line: &str, text: &str) -> Program {
    let audits = audit(type_line, text);
    let Some(super::NodeAbility::Spell(spell)) =
        audits.first().and_then(|row| row.lowered.as_ref())
    else {
        panic!("{text}: {audits:?}");
    };
    spell.program.clone()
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

/// The position and the second input of each instruction of one action.
fn actions(program: &Program, wanted: ActionKind) -> Vec<(usize, Option<i64>)> {
    program
        .operations
        .iter()
        .enumerate()
        .filter_map(|(at, operation)| {
            if let Operation::ApplyAction { kind, inputs, .. } = operation
                && *kind == wanted
            {
                Some((at, constant(program, inputs[1])))
            } else {
                None
            }
        })
        .gather::<Vec<_>>()
}

#[test]
fn a_group_move_asks_each_owner_for_an_order() {
    use ObjectSetZoneChangeMode::{AtBottomOfOwnersLibraries, OnTopOfOwnersLibraries};
    for (type_line, text, mode) in [
        (
            "Sorcery",
            "Put two target lands on top of their owners' libraries.",
            OnTopOfOwnersLibraries,
        ),
        (
            "Instant",
            "Put all enchantments on top of their owners' libraries.",
            OnTopOfOwnersLibraries,
        ),
        (
            "Sorcery",
            "Put all creatures on the bottom of their owners' libraries.",
            AtBottomOfOwnersLibraries,
        ),
        (
            "Instant",
            "Put any number of target creature cards from your graveyard on top of your library.\nDraw a card.",
            OnTopOfOwnersLibraries,
        ),
        (
            "Instant",
            "Draw three cards, then put two cards from your hand on the bottom of your library in any order.",
            AtBottomOfOwnersLibraries,
        ),
    ] {
        let program = program(type_line, text);
        let asked = actions(&program, ActionKind::PlayersObjectSelection);
        let moved = actions(&program, ActionKind::ObjectSetZoneChange);
        let [(asked_at, choosers)] = asked.as_slice() else {
            panic!("{text}: {program:?}");
        };
        let [(moved_at, moved_mode)] = moved.as_slice() else {
            panic!("{text}: {program:?}");
        };
        assert_eq!(*choosers, Some(ChoosingPlayers::Owners.operand()));
        assert_eq!(*moved_mode, Some(i64::from(mode.tag())), "{text}");
        assert!(asked_at < moved_at, "{text}: {program:?}");
        assert!(staged_sequence(&program), "{text}: {program:?}");
    }
}

#[test]
fn a_text_that_names_who_orders_asks_that_player_once() {
    for (type_line, text) in [
        (
            "Instant",
            "Put up to three target cards from an opponent's graveyard on top of their library in any order.",
        ),
        (
            "Sorcery",
            "Put any number of target artifact cards from target player's graveyard on top of their library in any order.",
        ),
    ] {
        let program = program(type_line, text);
        let asked = actions(&program, ActionKind::PlayersObjectSelection);
        let [(_, choosers)] = asked.as_slice() else {
            panic!("{text}: {program:?}");
        };
        assert_eq!(
            *choosers,
            Some(ChoosingPlayers::Arranger.operand()),
            "{text}"
        );
        assert!(staged_sequence(&program), "{text}: {program:?}");
    }
}

#[test]
fn near_misses_stay_refused() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    // The last field says whether cards print the form. A form that no card
    // prints can be one that the grammar does not read, which compiles nothing.
    for (text, expected, printed) in [
        // The choices of several players come before the orders, and the
        // record of those choices holds cards that the other owner does not
        // know.
        (
            "Each player puts two cards from their hand on top of their library.",
            "library order",
            true,
        ),
        // A depth below the top has no order among several cards here.
        (
            "Put two target lands into their owners' libraries third from the top.",
            "library",
            false,
        ),
    ] {
        let source = super::tests::probe_source("Sorcery", text);
        let audits = match compiler.audit_nodes(&source) {
            Ok(audits) => audits,
            Err(error) => {
                assert!(!printed, "{text}: {error:?}");
                continue;
            }
        };
        assert!(
            audits.iter().all(|row| row.lowered.is_none()),
            "{text}: {audits:?}"
        );
        let refusals = audits
            .iter()
            .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
            .gather::<Vec<_>>();
        assert!(
            refusals.iter().any(|refusal| refusal.contains(expected)),
            "{text}: {refusals:?}"
        );
    }
}

const ATTACKS: &str = "Whenever this creature attacks, ";

fn attack_trigger(body: &str) -> Program {
    let audits = audit("Creature — Spirit", &format!("{ATTACKS}{body}"));
    let Some(super::NodeAbility::Triggered(triggered)) =
        audits.first().and_then(|row| row.lowered.as_ref())
    else {
        panic!("{body}: {audits:?}");
    };
    triggered.body.program.clone()
}

#[test]
fn a_card_put_attacking_lets_its_controller_choose_what_it_attacks() {
    for body in [
        "return target creature card from your graveyard to the battlefield tapped and attacking.",
        "you may put a creature card from your hand onto the battlefield tapped and attacking.",
        // The payment comes first. The engine commits it before the question.
        "you may pay {1}. If you do, return target creature card from your graveyard to the battlefield tapped and attacking.",
    ] {
        let program = attack_trigger(body);
        assert!(
            format!("{:?}", program.operations).contains("PutAttackingWithChoice"),
            "{body}: {program:?}"
        );
    }
}

#[test]
fn an_attacking_entry_no_root_can_rebuild_stays_refused() {
    let text = "Whenever this creature blocks a creature, you may return this creature to its owner's hand. If you do, you may put a creature card from your hand onto the battlefield blocking that creature.";
    let audits = audit("Creature — Spirit", text);
    assert!(
        audits.iter().any(|row| row.lowered.is_none()
            && row
                .refusals
                .iter()
                .any(|refusal| format!("{refusal:?}").contains("blocking entry"))),
        "{text}: {audits:?}"
    );
}

/// The library is shuffled also when the card left the graveyard before the
/// ability resolved (rule 701.24c).
#[test]
fn a_dead_card_that_left_still_shuffles_its_library() {
    let audits = audit(
        "Creature — Dragon",
        "When this creature dies, shuffle it into its owner's library.",
    );
    let Some(super::NodeAbility::Triggered(triggered)) =
        audits.first().and_then(|row| row.lowered.as_ref())
    else {
        panic!("{audits:?}");
    };
    let zone_test = triggered
        .body
        .program
        .operations
        .iter()
        .find(|operation| matches!(operation, Operation::If { .. }));
    let Some(Operation::If {
        then_operations,
        else_operations,
        ..
    }) = zone_test
    else {
        panic!("{:?}", triggered.body.program);
    };
    let shuffles = |operations: &[Operation]| {
        operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ShuffleLibrary,
                    ..
                }
            )
        })
    };
    assert!(shuffles(then_operations));
    assert!(shuffles(else_operations));
}

/// Rule 401.4: the engine draws a random order, which no owner arranges.
#[test]
fn a_moved_set_takes_a_random_order() {
    let text = "Target player puts all the cards from their graveyard on the bottom of their library in a random order.";
    let audits = super::tests::audit("Sorcery", text);
    assert!(
        audits.iter().all(super::AbilityAudit::admitted),
        "{text}: {audits:?}"
    );
}

#[test]
fn opposing_creatures_are_marked_then_legal_targets_are_partitioned_by_owner() {
    let text = "When this enchantment enters, put a rejection counter on each creature your opponents control.\nAt the beginning of your end step, for each opponent, choose up to one target creature they control with a rejection counter on it. That creature's owner puts it on their choice of the top or bottom of their library.";
    let found = audit("Enchantment", text);
    let [entry, end] = found.as_slice() else {
        panic!("{found:?}");
    };
    let Some(super::NodeAbility::Triggered(entry)) = &entry.lowered else {
        panic!("{found:?}");
    };
    assert!(entry.body.targets.is_empty());
    assert!(entry.body.program.operations.iter().any(|op| matches!(
        op, Operation::Simultaneous { operations, .. } if matches!(
            operations.as_slice(), [Operation::ForEach { operations, .. }]
                if operations.iter().any(|inner| matches!(inner,
                    Operation::ProposeEvent { kind: vizier_rules::ProposalKind::CounterChange, .. }))
        )
    )));
    let Some(super::NodeAbility::Triggered(end)) = &end.lowered else {
        panic!("{found:?}");
    };
    let [group] = end.body.targets.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!(
        group.chooser,
        crate::TargetChooser::AbilityControllerForEachOpponent
    );
    assert_eq!((group.minimum, group.maximum), (0, 1));
    let program = &end.body.program;
    let asks = actions(program, ActionKind::PlayersObjectSelection);
    let moves = actions(program, ActionKind::ObjectSetZoneChange);
    assert_eq!(asks.len(), 1);
    assert_eq!(moves.len(), 1);
    assert_eq!(
        asks[0].1,
        Some(ChoosingPlayers::OwnerLibraryEdges.operand())
    );
    assert_eq!(
        moves[0].1,
        Some(i64::from(
            ObjectSetZoneChangeMode::AtBothEndsOfOwnersLibraries.tag()
        ))
    );
    assert!(asks[0].0 < moves[0].0);
    assert!(staged_sequence(program), "{program:?}");
}
